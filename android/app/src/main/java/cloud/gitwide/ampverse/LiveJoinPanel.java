package cloud.gitwide.ampverse;

import android.app.Activity;
import android.app.AlertDialog;
import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.content.Intent;
import android.content.Context;
import android.content.SharedPreferences;
import android.net.ConnectivityManager;
import android.net.LinkAddress;
import android.net.LinkProperties;
import android.net.Uri;
import android.os.Handler;
import android.os.Looper;
import android.widget.ArrayAdapter;
import android.widget.Spinner;
import android.widget.Button;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.Switch;
import android.widget.TextView;
import android.widget.Toast;
import androidx.media3.common.MediaItem;
import androidx.media3.common.MediaMetadata;
import java.io.IOException;
import java.net.Inet4Address;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.HashSet;
import java.util.List;
import java.util.Set;
import java.util.Map;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import org.json.JSONArray;
import org.json.JSONObject;

/** The paired connection carries requests. The listener fetches the sender's live audio directly. */
final class LiveJoinPanel {
    private static final String SHARE="share-live-playing";
    static final String OPEN_REQUESTS="open-live-join";
    private static final String CHANNEL="live-join-requests";
    private static final String JOIN_MODE="live-join-mode";
    private static final long RENEW_AFTER_MS=60_000;
    private static volatile LiveJoinPanel shown;
    private final Context context;
    private Activity activity;
    private final LiveJoinApi api;
    private final PlaylistSyncHttp connection;
    private final SharedPreferences settings;
    private Appearance appearance;
    private final ExecutorService worker=Executors.newSingleThreadExecutor();
    private LinearLayout entries;
    private TextView status;
    private String statusMessage="";
    private final Handler main=new Handler(Looper.getMainLooper());
    private final Runnable renew=()->{lastPublished="";publish();};
    private StatusEventStream events;
    private final Map<String,String> sharing=new HashMap<>();
    private final Map<String,String> waiting=new HashMap<>();
    private final Set<String> autoAllowed=new HashSet<>();
    private final Set<String> notified=new HashSet<>();
    private List<MediaItem> previousQueue=List.of();
    private int previousIndex;
    private long previousPosition;
    private String currentJoin="";
    private String lastPublished="";
    private boolean closed;
    private boolean refreshQueued;
    private boolean connectingEvents;
    private boolean refreshAgain;
    private long presenceRevision=-1;

    static void show(Activity activity){
        try{
            if(shown==null)shown=new LiveJoinPanel(activity);
            shown.open(activity);
        }catch(Exception error){Toast.makeText(activity,error.getMessage(),Toast.LENGTH_LONG).show();}
    }

    static void playbackChanged(){
        LiveJoinPanel panel=shown;
        if(panel!=null)panel.main.post(panel::playbackUpdated);
    }

    static void startIfSharing(Context context){
        if(shown!=null){
            shown.ensureEvents();
            return;
        }
        if(!context.getSharedPreferences("settings",0).getBoolean(SHARE,false))return;
        try{shown=new LiveJoinPanel(context);}
        catch(Exception unavailable){android.util.Log.d("AMPLiveJoin","Waiting for a paired server");}
    }

    static void playbackClosed(){
        if(shown!=null)shown.close();
    }

    private LiveJoinPanel(Context context)throws Exception{
        this.context=context.getApplicationContext();
        settings=this.context.getSharedPreferences("settings",0);
        connection=PlaylistSync.livePeerConnection(this.context);
        api=new LiveJoinApi(connection);
        ensureEvents();
        publish();
        refresh();
    }

    private void open(Activity activity){
        if(this.activity!=null||activity.isFinishing()||activity.isDestroyed())return;
        this.activity=activity;
        appearance=new Appearance(activity);
        LinearLayout body=new LinearLayout(activity);body.setOrientation(LinearLayout.VERTICAL);body.setPadding(20,8,20,8);
        status=new TextView(activity);status.setTextColor(appearance.text);status.setText(statusMessage);body.addView(status);
        Switch share=new Switch(activity);share.setText("Show what I’m listening to");share.setTextColor(appearance.text);
        share.setChecked(settings.getBoolean(SHARE,false));body.addView(share);
        share.setOnCheckedChangeListener((button,value)->{
            settings.edit().putBoolean(SHARE,value).apply();
            publish();
        });
        TextView who=new TextView(activity);
        who.setText("Who can join");
        who.setTextColor(appearance.text);
        body.addView(who);
        String[] modes={"ask","anyone","off"};
        Spinner joinMode=new Spinner(activity);
        ArrayAdapter<String> choices=new ArrayAdapter<>(activity,android.R.layout.simple_spinner_item,
                new String[]{"Ask me first","Anyone paired","Nobody"});
        choices.setDropDownViewResource(android.R.layout.simple_spinner_dropdown_item);
        joinMode.setAdapter(choices);
        String savedMode=settings.getString(JOIN_MODE,"ask");
        joinMode.setSelection("anyone".equals(savedMode)?1:"off".equals(savedMode)?2:0);
        joinMode.setOnItemSelectedListener(new android.widget.AdapterView.OnItemSelectedListener(){
            public void onNothingSelected(android.widget.AdapterView<?> view){}
            public void onItemSelected(android.widget.AdapterView<?> view,android.view.View row,int index,long id){
                if(!modes[index].equals(settings.getString(JOIN_MODE,"ask"))){
                    settings.edit().putString(JOIN_MODE,modes[index]).apply();
                    publish();
                }
            }
        });
        body.addView(joinMode);
        entries=new LinearLayout(activity);entries.setOrientation(LinearLayout.VERTICAL);body.addView(entries);
        ScrollView scroll=new ScrollView(activity);scroll.addView(body);
        AlertDialog dialog=new AlertDialog.Builder(activity).setTitle("Listen together").setView(scroll)
                .setNeutralButton("Refresh",null).setNegativeButton("Close",null).create();
        dialog.setOnShowListener(view->dialog.getButton(AlertDialog.BUTTON_NEUTRAL).setOnClickListener(button->refresh()));
        dialog.setOnDismissListener(view->{
            this.activity=null;
            appearance=null;
            entries=null;
            status=null;
            if(!settings.getBoolean(SHARE,false)&&sharing.isEmpty()&&waiting.isEmpty()&&currentJoin.isEmpty())close();
        });
        dialog.show();
        refresh();
    }

    private void ensureEvents(){
        if(closed||connectingEvents||events!=null&&events.active())return;
        connectingEvents=true;
        run(()->{
            try{
                String station=api.station();
                main.post(()->{
                    connectingEvents=false;
                    startEvents(station);
                });
            }catch(Exception error){
                main.post(()->connectingEvents=false);
                throw error;
            }
        });
    }

    private void startEvents(String station){
        if(closed)return;
        events=new StatusEventStream(connection.base,connection.server,station,new StatusEventStream.Listener(){
            public void state(JSONObject ignored){}
            public void disconnected(String message){main.post(()->{if(!closed)message("Live updates disconnected. Reconnect to the server.");});}
            public void changes(JSONObject changes){
                long next=changes.optLong("presence",-1);
                main.post(()->{if(!closed&&next!=presenceRevision){presenceRevision=next;refresh();}});
            }
        });
        events.start();
    }

    private interface Task{void run()throws Exception;}
    private void run(Task task){
        if(closed)return;
        worker.execute(()->{
            try{task.run();}
            catch(Exception error){main.post(()->{if(!closed)message(error.getMessage());});}
        });
    }

    private void playbackUpdated(){
        if(closed)return;
        if(!currentJoin.isEmpty()){
            androidx.media3.common.Player player=PlaybackService.player();
            MediaItem item=player==null?null:player.getCurrentMediaItem();
            if(item==null||!("amp-join-"+currentJoin).equals(item.mediaId))leave(currentJoin);
            else if(player.getPlayerError()!=null){
                leave(currentJoin);
                message("The live audio disconnected.");
            }
        }
        publish();
    }

    private void publish(){
        if(closed)return;
        MediaItem song=settings.getBoolean(SHARE,false)?PlaybackService.liveJoinSong():null;
        JSONObject details=null;
        try{
            if(song!=null){
                String title=presenceText(song.mediaMetadata.title);
                if(!title.isBlank())details=new JSONObject()
                        .put("title",title).put("artist",presenceText(song.mediaMetadata.artist));
            }
        }catch(Exception ignored){return;}
        String mode=details==null?"off":settings.getString(JOIN_MODE,"ask");
        String key=details==null?"off":mode+details;
        if(key.equals(lastPublished))return;
        lastPublished=key;
        main.removeCallbacks(renew);
        if(details!=null)main.postDelayed(renew,RENEW_AFTER_MS);
        JSONObject update=details;
        run(()->{
            try{api.presence(update,mode);}
            catch(Exception error){
                main.post(()->{if(lastPublished.equals(key))lastPublished="";});
                throw error;
            }
        });
    }

    private static String presenceText(CharSequence value){
        if(value==null)return "";
        StringBuilder clean=new StringBuilder();
        value.toString().codePoints().filter(point->!Character.isISOControl(point)).limit(256)
                .forEach(clean::appendCodePoint);
        return clean.toString();
    }

    private void refresh(){
        if(closed)return;
        ensureEvents();
        if(refreshQueued){refreshAgain=true;return;}
        refreshQueued=true;
        worker.execute(()->{
            try{
                JSONArray devices=api.presence(),requests=api.requests();
                main.post(()->{refreshQueued=false;if(!closed){render(devices,requests);refreshIfQueued();}});
            }catch(Exception error){
                main.post(()->{refreshQueued=false;if(!closed){message(error.getMessage());refreshIfQueued();}});
            }
        });
    }

    private void refreshIfQueued(){
        if(refreshAgain){refreshAgain=false;refresh();}
    }

    private void message(String text){
        statusMessage=text;
        if(status!=null)status.setText(text);
    }

    private void add(String label,Runnable action){
        if(entries==null)return;
        Button button=new Button(activity);button.setText(label);button.setAllCaps(false);button.setMinHeight(48);
        button.setOnClickListener(view->action.run());entries.addView(button);
    }

    private void render(JSONArray devices,JSONArray requests){
        if(entries!=null)entries.removeAllViews();
        message(devices.length()==0&&requests.length()==0?"No paired devices are sharing their playback.":"");
        for(int i=0;i<devices.length();i++){
            JSONObject peer=devices.optJSONObject(i);
            if(peer==null)continue;
            JSONObject song=peer.optJSONObject("now_playing");
            if(song==null)continue;
            if("off".equals(peer.optString("joinable"))){
                if(entries==null)continue;
                TextView nowPlaying=new TextView(activity);
                nowPlaying.setTextColor(appearance.text);
                nowPlaying.setText(peer.optString("name")+" is listening to "+song.optString("title"));
                entries.addView(nowPlaying);
                continue;
            }
            add("Join "+peer.optString("name")+" · "+song.optString("title"),()->run(()->{
                String id=api.request(peer.getString("device_id"));
                main.post(()->{if(!closed){waiting.put(id,peer.optString("name"));refresh();}});
            }));
        }
        Set<String> activeShares=new HashSet<>();
        boolean listeningStillAvailable=false;
        for(int i=0;i<requests.length();i++){
            JSONObject row=requests.optJSONObject(i);if(row==null)continue;
            String id=row.optString("id"),peer=row.optString("peer_name"),state=row.optString("status");
            if(row.optBoolean("incoming")){
                if("pending".equals(state)){
                    if(entries==null&&"ask".equals(settings.getString(JOIN_MODE,"ask"))&&notified.add(id))notifyRequest(peer);
                    if(settings.getBoolean(SHARE,false)&&"anyone".equals(settings.getString(JOIN_MODE,"ask"))
                            &&autoAllowed.add(id))allow(id);
                    add("Allow "+peer+" to listen",()->allow(id));
                    add("Not now · "+peer,()->run(()->{api.answer(id,null);main.post(this::refresh);}));
                    activeShares.add(id);
                }else if("ready".equals(state)){
                    activeShares.add(id);
                }
            }else if("ready".equals(state)){
                String stream=row.optString("stream","");
                if(id.equals(currentJoin)){
                    listeningStillAvailable=true;
                    add("Leave "+peer,()->leave(id));
                }
                else if(!stream.isEmpty()&&waiting.remove(id)!=null){
                    listen(id,peer,stream);
                    listeningStillAvailable=id.equals(currentJoin);
                }else if(!stream.isEmpty())add("Listen to "+peer,()->listen(id,peer,stream));
            }else if("left".equals(state)&&id.equals(currentJoin)){
                stopListening(id);
                message(peer+" stopped sharing the audio.");
            }else if(waiting.containsKey(id)){
                if("declined".equals(state)||"left".equals(state)){
                    waiting.remove(id);
                    message("declined".equals(state)?peer+" declined the request.":peer+" stopped sharing the audio.");
                }else message("Waiting for "+peer+" to allow listening.");
            }
        }
        autoAllowed.retainAll(activeShares);
        notified.retainAll(activeShares);
        sharing.entrySet().removeIf(output->{
            if(activeShares.contains(output.getKey()))return false;
            PlaybackService.stopPhoneSpeakerStream(output.getValue());
            return true;
        });
        if(!currentJoin.isEmpty()&&!listeningStillAvailable)stopListening(currentJoin);
    }

    @android.annotation.SuppressLint("NotificationPermission")
    private void notifyRequest(String peer){
        if(android.os.Build.VERSION.SDK_INT>=33&&context.checkSelfPermission(android.Manifest.permission.POST_NOTIFICATIONS)
                !=android.content.pm.PackageManager.PERMISSION_GRANTED)return;
        NotificationManager manager=context.getSystemService(NotificationManager.class);
        if(manager==null||!manager.areNotificationsEnabled())return;
        manager.createNotificationChannel(new NotificationChannel(CHANNEL,"Listen together requests",NotificationManager.IMPORTANCE_DEFAULT));
        Intent show=new Intent(context,MainActivity.class).putExtra("module","AMP Cast").putExtra(OPEN_REQUESTS,true)
                .addFlags(Intent.FLAG_ACTIVITY_CLEAR_TOP|Intent.FLAG_ACTIVITY_SINGLE_TOP);
        PendingIntent open=PendingIntent.getActivity(context,1,show,PendingIntent.FLAG_IMMUTABLE|PendingIntent.FLAG_UPDATE_CURRENT);
        try{
            manager.notify(CHANNEL,1,new Notification.Builder(context,CHANNEL)
                    .setSmallIcon(android.R.drawable.ic_dialog_info).setContentTitle("Listen together")
                    .setContentText(peer+" wants to listen with you.").setVisibility(Notification.VISIBILITY_PRIVATE)
                    .setContentIntent(open).setAutoCancel(true).build());
        }catch(SecurityException ignored){/* The request stays in the app. */}
    }

    private void allow(String id){
        if(sharing.containsKey(id))return;
        String stream;
        try{stream=PlaybackService.startPhoneSpeakerStream(localAddress());}
        catch(Exception error){message(error.getMessage());return;}
        sharing.put(id,stream);
        run(()->{
            try{api.answer(id,stream);}
            catch(Exception error){
                main.post(()->{sharing.remove(id);PlaybackService.stopPhoneSpeakerStream(stream);});
                throw error;
            }
            main.post(this::refresh);
        });
    }

    private String localAddress()throws IOException{
        ConnectivityManager manager=context.getSystemService(ConnectivityManager.class);
        LinkProperties links=manager==null?null:manager.getLinkProperties(manager.getActiveNetwork());
        if(links!=null)for(LinkAddress link:links.getLinkAddresses()){
            if(link.getAddress() instanceof Inet4Address&&link.getAddress().isSiteLocalAddress())
                return link.getAddress().getHostAddress();
        }
        throw new IOException("Connect this phone to the same Wi-Fi network.");
    }

    private void listen(String id,String peer,String stream){
        androidx.media3.common.Player player=PlaybackService.player();
        if(player==null){message("Open Player first.");return;}
        if(!currentJoin.isEmpty()&&!currentJoin.equals(id))leave(currentJoin);
        previousQueue=new ArrayList<>(player.getMediaItemCount());
        for(int index=0;index<player.getMediaItemCount();index++)previousQueue.add(player.getMediaItemAt(index));
        previousIndex=player.getCurrentMediaItemIndex();
        previousPosition=player.getCurrentPosition();
        currentJoin=id;
        PlaybackService.switchToPlayer();
        player.setMediaItem(new MediaItem.Builder().setMediaId("amp-join-"+id).setUri(Uri.parse(stream))
                .setMediaMetadata(new MediaMetadata.Builder().setTitle("Listening with "+peer).build()).build());
        player.prepare();player.play();refresh();
    }

    private void leave(String id){
        stopListening(id);
        run(()->{api.leave(id);main.post(this::refresh);});
    }

    private void stopListening(String id){
        if(!id.equals(currentJoin))return;
        currentJoin="";
        androidx.media3.common.Player player=PlaybackService.player();
        if(player!=null&&player.getCurrentMediaItem()!=null&&("amp-join-"+id).equals(player.getCurrentMediaItem().mediaId)){
            PhoneListening.stop(player);
            if(previousQueue.isEmpty())player.clearMediaItems();
            else player.setMediaItems(previousQueue,previousIndex,previousPosition);
        }
        previousQueue=List.of();
    }

    private void close(){
        if(closed)return;
        if(!currentJoin.isEmpty())leave(currentJoin);
        for(String id:waiting.keySet())run(()->api.leave(id));
        waiting.clear();
        for(String url:sharing.values())PlaybackService.stopPhoneSpeakerStream(url);
        sharing.clear();
        run(()->api.presence(null,"off"));
        closed=true;main.removeCallbacks(renew);if(events!=null)events.close();worker.shutdown();
        if(shown==this)shown=null;
    }
}
