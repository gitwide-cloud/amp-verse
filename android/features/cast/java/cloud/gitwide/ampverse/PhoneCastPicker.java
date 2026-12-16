package cloud.gitwide.ampverse;

import android.app.*;
import android.content.*;
import android.net.*;
import android.widget.*;
import java.net.*;
import java.util.*;
import java.util.concurrent.*;
import org.json.*;

/** Destinations for this phone's live master, independent of Library and station listening. */
public final class PhoneCastPicker {
    private record DlnaCast(String name,String url) {}
    private static final Map<String,DlnaCast> activeDlna=new LinkedHashMap<>();
    private static final Map<String,String> activeAmp=new LinkedHashMap<>();
    private final LinearLayout outputRows;
    private final Activity activity;private final Appearance colors;private final LinearLayout rows;private final TextView status;
    private final ExecutorService worker=Executors.newSingleThreadExecutor();private final AlertDialog dialog;
    private boolean closed,dlnaStarting;private long generation;
    public static void show(Activity activity){new PhoneCastPicker(activity);}
    private PhoneCastPicker(Activity activity){
        this.activity=activity;colors=new Appearance(activity);rows=new LinearLayout(activity);rows.setOrientation(LinearLayout.VERTICAL);rows.setPadding(20,12,20,12);
        status=new TextView(activity);status.setTextColor(colors.text);status.setText("Send this phone's Player or DJ mix. The phone keeps playing and must stay connected.");rows.addView(status);
        if(!activity.getSharedPreferences("settings",0).getBoolean("owned-pcm-master-candidate",false)){TextView setup=new TextView(activity);setup.setTextColor(colors.text);setup.setText("Live casting needs the phone audio mixer. Enable Live casting audio in Audio settings while playback is stopped, then restart AMP Verse.");rows.addView(setup);add("Audio settings",()->activity.startActivity(new Intent(activity,SettingsActivity.class)));}
        add("Google Cast",()->google());add("DLNA speakers & TVs",()->dlna());
        add("AMP Verse receivers",()->amp());add("Stop this phone's cast",()->{generation++;PlaybackService.stopPhoneBroadcast();status.setText("Phone casting stopped. Local playback is unchanged.");showActiveOutputs();});
        outputRows=new LinearLayout(activity);outputRows.setOrientation(LinearLayout.VERTICAL);
        rows.addView(outputRows);showActiveOutputs();
        ScrollView scroll=new ScrollView(activity);scroll.addView(rows);
        dialog=new AlertDialog.Builder(activity).setTitle("Cast your audio").setView(scroll).setNegativeButton("Close",null).create();
        dialog.setOnDismissListener(d->{closed=true;generation++;worker.shutdown();});dialog.show();
    }
    private void add(String label,Runnable run){add(rows,label,run);}
    private void add(LinearLayout parent,String label,Runnable run){Button button=new Button(activity);button.setAllCaps(false);button.setText(label);button.setTextColor(colors.text);button.setBackground(Chrome.button(colors,false));button.setMinHeight(Math.round(48*activity.getResources().getDisplayMetrics().density));button.setOnClickListener(v->run.run());parent.addView(button);}
    private void fail(Exception error){status.setText(error.getMessage()==null?"Could not connect to the receiver":error.getMessage());}
    private interface Task{void run()throws Exception;}
    private void work(Task task){if(closed)return;worker.execute(()->{try{task.run();}catch(Exception error){activity.runOnUiThread(()->{if(!closed)fail(error);});}});}
    static String address(Activity activity)throws Exception{
        ConnectivityManager manager=activity.getSystemService(ConnectivityManager.class);LinkProperties links=manager==null?null:manager.getLinkProperties(manager.getActiveNetwork());
        if(links!=null)for(LinkAddress link:links.getLinkAddresses())if(link.getAddress() instanceof Inet4Address&&link.getAddress().isSiteLocalAddress())return link.getAddress().getHostAddress();
        throw new java.io.IOException("Connect this phone and the receiver to the same Wi-Fi network.");
    }
    private String stream()throws Exception{return PlaybackService.startPhoneSpeakerStream(address(activity));}
    private void google(){try{
        String url=stream();activity.startActivity(new Intent(activity,GoogleCastActivity.class).putExtra("stream",url).putExtra("title","AMP Verse · "+(PlaybackService.owner().equals("dj")?"Phone DJ mix":"Phone Player")).putExtra("phone_master",true).putExtra("phone_master_stop",new android.os.ResultReceiver(new android.os.Handler(android.os.Looper.getMainLooper())){@Override protected void onReceiveResult(int code,android.os.Bundle data){PlaybackService.stopPhoneSpeakerStream(url);}}));dialog.dismiss();
    }catch(Exception error){fail(error);}}
    private void dlna(){if(dlnaStarting)return;status.setText("Looking for DLNA speakers and TVs…");final long request=++generation;
        work(()->{List<DlnaOutput.Receiver> found=DlnaOutput.discover();activity.runOnUiThread(()->{
            if(closed||request!=generation)return;if(found.isEmpty()){status.setText("No DLNA receivers found. Check Wi-Fi and the receiver's media-sharing setting.");return;}
            chooseDlna(found);
        });});
    }

    private void chooseDlna(List<DlnaOutput.Receiver> found){
        String[] labels=new String[found.size()];
        for(int i=0;i<found.size();i++)labels[i]=found.get(i).name;
        boolean[] selected=new boolean[found.size()];
        AlertDialog choose=new AlertDialog.Builder(activity)
                .setTitle("Choose up to 4 DLNA speakers or TVs")
                .setMultiChoiceItems(labels,selected,(prompt,index,checked)->{
                    selected[index]=checked;
                    int count=0;
                    for(boolean on:selected)if(on)count++;
                    AlertDialog current=(AlertDialog)prompt;
                    if(count>4){
                        selected[index]=false;
                        current.getListView().setItemChecked(index,false);
                        Toast.makeText(activity,"Choose up to 4 speakers or TVs",Toast.LENGTH_SHORT).show();
                        count--;
                    }
                    current.getButton(AlertDialog.BUTTON_POSITIVE).setEnabled(count>0);
                })
                .setPositiveButton("Cast",(prompt,which)->{
                    List<DlnaOutput.Receiver> speakers=new ArrayList<>();
                    for(int i=0;i<selected.length;i++)if(selected[i])speakers.add(found.get(i));
                    startDlna(speakers);
                })
                .setNegativeButton("Cancel",null).create();
        choose.setOnShowListener(prompt->choose.getButton(AlertDialog.BUTTON_POSITIVE).setEnabled(false));
        choose.show();
    }

    private void showActiveOutputs(){
        activeDlna.values().removeIf(output->!PlaybackService.phoneSpeakerOutputActive(output.url()));
        activeAmp.keySet().removeIf(base->!PlaybackService.phoneAmpOutputActive(base));
        outputRows.removeAllViews();
        for(var entry:activeDlna.entrySet()){
            String url=entry.getValue().url(),receiver=entry.getValue().name();
            add(outputRows,"Stop "+receiver,()->{
                PlaybackService.stopPhoneSpeakerStream(url);
                showActiveOutputs();
                status.setText("Stopped casting to "+receiver);
            });
        }
        for(var entry:activeAmp.entrySet()){
            String base=entry.getKey(),receiver=entry.getValue();
            add(outputRows,"Stop "+receiver,()->{
                PlaybackService.stopPairedAmpOutput(base);
                showActiveOutputs();
                status.setText("Stopped casting to "+receiver);
            });
        }
    }

    private void startDlna(List<DlnaOutput.Receiver> speakers){
        Map<DlnaOutput.Receiver,String> outputs=new LinkedHashMap<>();
        try{
            showActiveOutputs();
            for(DlnaOutput.Receiver receiver:speakers){
                if(!activeDlna.containsKey(receiver.control.toString()))outputs.put(receiver,stream());
            }
            if(outputs.isEmpty()){status.setText("Already casting to the selected outputs.");return;}
            dlnaStarting=true;
            long request=++generation;
            status.setText("Connecting to "+outputs.size()+(outputs.size()==1?" receiver…":" receivers…"));
            work(()->{
                List<DlnaOutput.Result> results=DlnaOutput.playGroup(outputs,DlnaOutput::play);
                activity.runOnUiThread(()->{
                    dlnaStarting=false;
                    List<String> lines=new ArrayList<>();
                    for(DlnaOutput.Result result:results){
                        String url=outputs.get(result.receiver());
                        if(result.error()!=null)PlaybackService.stopPhoneSpeakerStream(url);
                        else if(PlaybackService.phoneSpeakerOutputActive(url))activeDlna.put(result.receiver().control.toString(),new DlnaCast(result.receiver().name,url));
                        lines.add(result.receiver().name+" · "+
                                (result.error()==null?"Cast started":result.error()));
                    }
                    if(closed||request!=generation)return;
                    showActiveOutputs();
                    status.setText(String.join("\n",lines));
                });
            });
        }catch(Exception error){
            dlnaStarting=false;
            for(String url:outputs.values())PlaybackService.stopPhoneSpeakerStream(url);
            fail(error);
        }
    }

    private void amp(){
        try{JSONArray saved=ServerConnections.get(activity).registry.snapshot().getJSONArray("servers");showAmp(saved);}
        catch(Exception error){fail(error);}
    }
    private void showAmp(JSONArray saved)throws Exception {
        List<JSONObject> choices=new ArrayList<>();for(int i=0;i<saved.length();i++){JSONObject row=saved.getJSONObject(i);if(ReceiverDiscovery.capable(row.optJSONObject("capabilities")))choices.add(row);}
        String[] labels=new String[choices.size()+1];for(int i=0;i<choices.size();i++)labels[i]=ServerRegistry.label(choices.get(i));labels[choices.size()]="Find receivers";
        new AlertDialog.Builder(activity).setTitle("AMP Verse receivers").setItems(labels,(d,n)->{
            if(n==choices.size()){status.setText("Looking for AMP Verse receivers…");work(()->{List<JSONObject> found=ReceiverDiscovery.find();for(JSONObject host:found)ServerConnections.get(activity).registry.remember(host);JSONArray updated=ServerConnections.get(activity).registry.snapshot().getJSONArray("servers");activity.runOnUiThread(()->{if(!closed)try{status.setText(found.isEmpty()?"No new receivers found. Turn on the receiver's listener server.":"Choose a receiver");showAmp(updated);}catch(Exception error){fail(error);}});});return;}
            JSONObject receiver=choices.get(n);
            JSONObject capabilities=receiver.optJSONObject("capabilities");
            if(capabilities!=null&&capabilities.optInt("paired_receiver")>0){sendAmp(receiver,"");return;}
            EditText password=new EditText(activity);password.setHint("Password, if set on the receiver");password.setInputType(129);
            new AlertDialog.Builder(activity).setTitle("Cast to "+labels[n]).setMessage("Play this phone's live mix on this receiver's speakers.").setView(password).setPositiveButton("Cast",(confirm,which)->sendAmp(receiver,password.getText().toString())).setNegativeButton("Cancel",null).show();
        }).setNegativeButton("Cancel",null).show();
    }
    private void sendAmp(JSONObject receiver,String password){final long request=++generation;status.setText("Connecting to "+ServerRegistry.label(receiver)+"…");
        work(()->{CastClient client=new CastClient(receiver.getString("base"),password);JSONObject snapshot=client.connect();if(!receiver.getString("id").equals(snapshot.optString("server_id")))throw new java.io.IOException("Receiver identity changed. Find it again before casting.");JSONObject caps=snapshot.optJSONObject("capabilities");if(caps==null||!caps.optBoolean("server_output_control"))throw new java.io.IOException("Turn on speaker output on this AMP Verse receiver, or update its listener server.");
            boolean pairedReceiver=caps.optInt("paired_receiver")>0;
            if(pairedReceiver&&!DeviceKey.ensureReceiverPaired(activity.getApplicationContext(),client.base,snapshot.getString("server_id")))
                throw new java.io.IOException("Pair this phone with the receiver before casting. Check Devices in the receiver's settings.");
            activity.runOnUiThread(()->{if(closed||request!=generation)return;
                
                String label=ServerRegistry.label(receiver);
                java.util.function.Consumer<String> feedback=text->activity.runOnUiThread(()->{
                    if(PlaybackService.phoneAmpOutputActive(client.base))activeAmp.put(client.base,label);
                    if(!closed){showActiveOutputs();status.setText(label+" · "+text);}
                });
                if(pairedReceiver){
                    try{status.setText(PlaybackService.startPairedAmpOutput(client,address(activity),feedback));}
                    catch(Exception error){fail(error);}
                }else status.setText(PlaybackService.castToAmpSpeakers(client,false,feedback));
            });
        });
    }
}
