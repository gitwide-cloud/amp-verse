package cloud.gitwide.ampverse;
import android.app.*;
import android.widget.*;
import org.json.*;
import java.util.concurrent.*;
import java.util.function.Supplier;

/** Shared Full/standalone saved-library flow. Network/storage work never runs on the UI thread. */
final class CastLibraryView extends LinearLayout {
    private final Activity a;private final Appearance colors;private final CastPanel.Listener listener;private final Supplier<CastClient> selected;private final java.util.function.Consumer<String> download;
    private final ExecutorService worker=Executors.newSingleThreadExecutor();
    private final TextView status;private final Spinner output;private final LinearLayout rows,lists;private final EditText query;
    private volatile CastClient client;private volatile JSONObject identity;private JSONArray catalog=new JSONArray();private int offset,total;private volatile int outputChoice;private String downloadJob="";private boolean busy,supported,privateAudio;private volatile boolean closed;private volatile long epoch;
    CastLibraryView(Activity a,Appearance colors,CastPanel.Listener listener,Supplier<CastClient> selected,java.util.function.Consumer<String> download){
        super(a);this.a=a;this.colors=colors;this.listener=listener;this.selected=selected;this.download=download;setOrientation(VERTICAL);setVisibility(GONE);
        addView(label("Server playlists",20));status=label("Choose Player or DJ. Songs stream to this phone; the server radio stays separate.",14);addView(status);
        output=new Spinner(a);output.setAdapter(new ArrayAdapter<>(a,android.R.layout.simple_spinner_dropdown_item,new String[]{"This phone · AMP Player"}));outputChoice=0;
        query=new EditText(a);rows=new LinearLayout(a);
        addView(button("Refresh playlists",this::loadLists));
        addView(button("Manage playlists and downloads in Library",()->CastPanel.openLibrary(a,false)));
        lists=new LinearLayout(a);lists.setOrientation(VERTICAL);addView(lists);
    }
    private TextView label(String text,int size){TextView v=new TextView(a);v.setText(text);v.setTextSize(size);v.setTextColor(colors.text);v.setPadding(0,8,0,8);return v;}
    private Button button(String text,Runnable action){Button b=new Button(a);b.setText(text);b.setAllCaps(false);b.setTextColor(Chrome.ink(colors,false));b.setBackground(Chrome.button(colors,false));b.setMinHeight((int)(48*getResources().getDisplayMetrics().density));b.setOnClickListener(v->action.run());return b;}
    private boolean current(CastClient c){return !closed&&c!=null&&client==c&&selected.get()==c;}
    void bind(CastClient c,JSONObject status){epoch++;client=c;identity=status;supported=CastLibraryModel.supports(status);privateAudio=status.optJSONObject("capabilities")!=null&&"library_path_v1".equals(status.optJSONObject("capabilities").optString("private_audio"));setVisibility(VISIBLE);rows.removeAllViews();lists.removeAllViews();query.setText("");this.status.setText(supported?"Choose a playlist to stream here. Library manages sync and downloads.":"Update this server for Library streaming. Browsing does not start a radio.");loadLists();}
    private interface Task {String run(CastClient c,long version)throws Exception;}
    private void work(Task task){CastClient c=client;long version=epoch;if(!current(c)||busy)return;busy=true;status.setText("Loading selected server…");worker.execute(()->{String message;try{if(!current(c)||version!=epoch)throw new IllegalStateException("Selected server changed");message=task.run(c,version);}catch(Exception e){message="Selected server request failed. Check Advanced connection/access; saved drafts were retained.";}String result=message;a.runOnUiThread(()->{busy=false;if(current(c)&&version==epoch)status.setText(result);else if(!closed&&current(client))load(0);});});}
    private void ui(CastClient c,long version,Runnable action){a.runOnUiThread(()->{if(current(c)&&version==epoch)action.run();});}
    private JSONObject authority()throws JSONException{return new JSONObject().put("server_id",identity.getString("server_id")).put("library_id",identity.getString("library_id"));}
    private void load(int page){String search=query.getText().toString();work((c,v)->{JSONObject data=c.get("/api/studio/tracks?offset="+page+"&limit=50&q="+android.net.Uri.encode(search));JSONArray tracks=data.getJSONArray("tracks");if(tracks.length()>50)throw new JSONException("Unexpected server page");for(int i=0;i<tracks.length();i++){JSONObject row=tracks.getJSONObject(i);row.put("path",CastLibraryModel.catalogPath(row.getString("path")));}ui(c,v,()->{offset=page;total=data.optInt("total");catalog=tracks;rows.removeAllViews();for(int i=0;i<tracks.length();i++){JSONObject t=tracks.optJSONObject(i);LinearLayout song=new LinearLayout(a);song.addView(button(t.optString("title",t.optString("path")),()->playPaths(new JSONArray().put(t.optString("path")))),new LayoutParams(0,-2,1));song.addView(button("Download",()->downloadPath(t)));rows.addView(song);}});return "Songs "+(page+1)+"–"+(page+tracks.length())+" of "+data.optInt("total")+" · "+identity.optString("station_name","selected server");});}
    private void playPaths(JSONArray paths){playPaths(paths,"");}
    private void playPaths(JSONArray paths,String note){final boolean speakers=output.getSelectedItemPosition()==1;
        if(speakers&&!supported||!speakers&&!privateAudio){status.setText("Update selected server for this library output");return;}
        if(!speakers&&!listener.phoneAvailable()){status.setText("Open matching AMP Player for phone listening");return;}
        final JSONObject captured=identity;
        work((c,v)->{c.status();if(!current(c)||v!=epoch||outputChoice!=(speakers?1:0))throw new IllegalStateException("Selected output changed");
            if(speakers){c.post("/api/player/play",CastLibraryModel.play(captured.getString("library_id"),paths,true));return "Server speaker playback requested; verify its audio device.";}
            JSONObject args=new JSONObject().put("server_id",captured.getString("server_id")).put("library_id",captured.getString("library_id")).put("tracks",paths);
            c.withPrivateAuthorization((base,password,server,library)->{try{args.put("base",base).put("password",password);}catch(JSONException e){throw new IllegalStateException(e);}});
            JSONObject prepared=ModuleRpc.call(a,"player_private_prepare",args);
            if(!current(c)||v!=epoch||outputChoice!=0)throw new IllegalStateException("Output selection changed; phone playback was kept");
            ModuleRpc.call(a,"player_private_play",prepared);
            return "Streaming files through AMP Player. Server program and offline files are unchanged."+note;
        });
    }
    private void stop(){if(output.getSelectedItemPosition()==0){listener.stopListening();status.setText("Phone listening stopped; server program unchanged");}else work((c,v)->{c.status();if(!current(c)||v!=epoch)throw new IllegalStateException("Selected server changed");c.command(false);return "Selected server program stopped";});}
    private void enable(){CastClient c=client;if(!current(c))return;new AlertDialog.Builder(a).setTitle("Enable saved-playlist sync?").setMessage("Use this selected server/library for saved edits? AMP Player retains drafts and encrypts an optional configured access code; open LAN servers need no code. Sync pulls do not replace playback or open editors.").setPositiveButton("Enable",(d,n)->work((owner,v)->{final JSONObject args=authority();owner.withPrivateAuthorization((base,password,server,library)->{try{args.put("base",base).put("password",password);}catch(JSONException e){throw new IllegalStateException(e);}});return ModuleRpc.call(a,"playlist_sync_enable",args).optString("message");})).setNegativeButton("Cancel",null).show();}
    private void loadLists(){work((c,v)->{JSONObject snapshot=c.get("/api/sync/v1/playlists");if(!identity.getString("server_id").equals(snapshot.getString("server_id"))||!identity.getString("library_id").equals(snapshot.getString("library_id")))throw new JSONException("Server/library changed");JSONArray docs=snapshot.getJSONArray("documents");if(docs.length()>1000)throw new JSONException("Too many playlists");ui(c,v,()->{lists.removeAllViews();for(int i=0;i<docs.length();i++){JSONObject e=docs.optJSONObject(i);String name=e.optJSONObject("document").optString("name");LinearLayout row=new LinearLayout(a);Button player=button(name+" · Player",()->playSaved(e,false));player.setContentDescription("Stream "+name+" to Player");row.addView(player,new LayoutParams(0,-2,1));Button dj=button("DJ",()->playSaved(e,true));dj.setContentDescription("Stream "+name+" to DJ");row.addView(dj);lists.addView(row);}});return docs.length()+" server playlists · Choose Player or DJ";});}
    private void create(boolean smart){EditText name=new EditText(a);name.setHint("Saved server playlist name");new AlertDialog.Builder(a).setTitle(smart?"New Smart Playlist":"New server playlist").setView(name).setPositiveButton("Create",(d,n)->{String value=name.getText().toString().trim();work((c,v)->ModuleRpc.call(a,"playlist_sync_create",authority().put("smart",smart).put("name",value)).optString("message"));}).setNegativeButton("Cancel",null).show();}
    private void open(JSONObject envelope){playSaved(envelope,false);}
    private void playSaved(JSONObject envelope,boolean dj){
        final JSONObject captured=identity;
        if(outputChoice==0){
            JSONObject caps=captured.optJSONObject("capabilities");if(caps==null||!"library_path_v1".equals(caps.optString("playlist_snapshot"))){status.setText("Update selected server for saved playlist snapshots");return;}
            work((c,v)->{
                JSONObject args=new JSONObject().put("server_id",captured.getString("server_id")).put("library_id",captured.getString("library_id")).put("playlist_id",envelope.getString("document_id")).put("revision",envelope.getString("revision"));
                c.withPrivateAuthorization((base,password,server,library)->{try{args.put("base",base).put("password",password);}catch(JSONException e){throw new IllegalStateException(e);}});
                JSONObject prepared=ModuleRpc.call(a,"player_private_saved_prepare",args);
                if(!current(c)||v!=epoch||outputChoice!=0){ModuleRpc.call(a,"player_private_discard",prepared);throw new IllegalStateException("Selected playlist output changed");}
                ModuleRpc.call(a,dj?"player_private_dj":"player_private_play",prepared);
                return dj?"Playlist loaded in DJ. Press Start Auto DJ when ready.":"Streaming playlist through Player.";});return;
        }
        if(!supported){status.setText("Update server for saved Player playlist support");return;}
        work((c,v)->{c.status();if(!current(c)||v!=epoch||outputChoice!=1)throw new IllegalStateException("Selected output changed");c.post("/api/player/play",CastLibraryModel.savedPlay(captured.getString("library_id"),envelope,true));return "Saved playlist requested on server speakers; unavailable occurrences are reported by server status.";});
    }
    private void downloadPath(JSONObject song){final JSONObject captured=identity;work((c,v)->{JSONObject args=new JSONObject().put("server_id",captured.getString("server_id")).put("library_id",captured.getString("library_id")).put("path",song.getString("path")).put("title",song.optString("title"));c.withPrivateAuthorization((base,password,server,library)->{try{args.put("base",base).put("password",password);}catch(JSONException e){throw new IllegalStateException(e);}});if(!current(c)||v!=epoch)throw new IllegalStateException("Selected server changed");String job=ModuleRpc.call(a,"download_private",args).getString("job");ui(c,v,()->{downloadJob=job;pollDownload(c,v,job);});return "Downloading audio only · existing cues/playback unchanged";});}
    private void pollDownload(CastClient c,long version,String job){if(!current(c)||version!=epoch)return;a.getWindow().getDecorView().postDelayed(()->{if(!current(c)||version!=epoch)return;worker.execute(()->{try{JSONObject value=ModuleRpc.call(a,"job",new JSONObject().put("job",job));ui(c,version,()->{status.setText(value.optString("status"));if(!value.optBoolean("done"))pollDownload(c,version,job);});}catch(Exception e){ui(c,version,()->status.setText("Download status unavailable; check Offline playlists"));}});},1000);}
    private void add(JSONObject draft){String[] names=new String[catalog.length()];for(int i=0;i<names.length;i++)names[i]=catalog.optJSONObject(i).optString("title",catalog.optJSONObject(i).optString("path"));final JSONArray captured=catalog;new AlertDialog.Builder(a).setTitle("Add from current library page · duplicates allowed").setItems(names,(d,n)->{try{String path=CastLibraryModel.path(captured.getJSONObject(n).getString("path"));draft.getJSONArray("tracks").put(new JSONObject().put("library_id",identity.getString("library_id")).put("relative_path",path).put("track_key",trackKey(path)));}catch(Exception e){status.setText(e.getMessage());}}).setNegativeButton("Close",null).show();}
    private static String trackKey(String path)throws Exception {byte[] hash=java.security.MessageDigest.getInstance("SHA-256").digest(path.getBytes(java.nio.charset.StandardCharsets.UTF_8));return String.format(java.util.Locale.ROOT,"song_%064x",new java.math.BigInteger(1,hash));}
    private void order(JSONObject draft){try{JSONArray refs=draft.getJSONArray("tracks");String[] names=new String[refs.length()];for(int i=0;i<names.length;i++)names[i]=(i+1)+". "+refs.getJSONObject(i).getString("relative_path");new AlertDialog.Builder(a).setTitle("Saved order · missing references retained").setItems(names,(d,n)->new AlertDialog.Builder(a).setItems(new String[]{"Move up","Move down","Remove"},(x,op)->{try{java.util.List<JSONObject> all=new java.util.ArrayList<>();for(int i=0;i<refs.length();i++)all.add(refs.getJSONObject(i));if(op==0&&n>0)java.util.Collections.swap(all,n,n-1);if(op==1&&n+1<all.size())java.util.Collections.swap(all,n,n+1);if(op==2)all.remove(n);draft.put("tracks",new JSONArray(all));order(draft);}catch(Exception e){status.setText(e.getMessage());}}).show()).setNegativeButton("Done",null).show();}catch(Exception e){status.setText(e.getMessage());}}
    void close(){closed=true;epoch++;worker.shutdownNow();}
}
