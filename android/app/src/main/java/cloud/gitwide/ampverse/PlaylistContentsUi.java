package cloud.gitwide.ampverse;

import android.app.*;
import android.content.*;
import android.os.*;
import android.view.*;
import android.widget.*;
import androidx.media3.common.MediaItem;
import java.util.*;
import java.util.concurrent.*;
import org.json.*;

/** Opening a playlist browses it. Audio changes only through the explicit Play actions. */
final class PlaylistContentsUi {
    interface Actions { void play(JSONObject list, boolean dj); void edit(JSONObject list); void manage(JSONObject list); }
    static void show(Activity activity, Appearance colors, JSONObject list, Actions actions) {
        new View(activity, colors, list, actions).show();
    }
    private static final class Drag {
        final int index; final String document;
        Drag(int index, String document) { this.index=index; this.document=document; }
    }
    private static final class View implements Application.ActivityLifecycleCallbacks {
        final Activity activity; final Appearance colors; final Actions actions;
        final Handler main=new Handler(Looper.getMainLooper());
        final ExecutorService work=Executors.newSingleThreadExecutor();
        final ExecutorService projectionWork=Executors.newSingleThreadExecutor();
        final LinearLayout body; final ListView songs; final TextView note; final AlertDialog dialog;
        final Rows adapter=new Rows(); final Runnable changed=this::changed;
        final SharedPreferences localPreferences;
        final SharedPreferences.OnSharedPreferenceChangeListener localChanged=(preferences,key)->{if("lists".equals(key)&&!this.list.has("_sync_envelope")&&!this.closed)load();};
        JSONObject list, metadata; JSONArray rows=new JSONArray();String rowsDocument="", renderedRows="";
        final boolean readOnly;
        volatile boolean closed; boolean savedOnly; volatile long generation; long projectionGeneration; Set<String> downloadedKeys=Collections.emptySet();
        View(Activity activity, Appearance colors, JSONObject list, Actions actions) {
            this.activity=activity; this.colors=colors; this.list=list; this.actions=actions;this.localPreferences=activity.getSharedPreferences("phone-playlists",0);
            readOnly=PlaylistSync.ownedByAnotherDevice(activity,list);
            body=new LinearLayout(activity); body.setOrientation(LinearLayout.VERTICAL); body.setPadding(dp(12),dp(4),dp(12),0);
            LinearLayout controls=new LinearLayout(activity);
            controls.addView(button("Play",()->freshAction(source->actions.play(source,false))),new LinearLayout.LayoutParams(0,-2,1));
            controls.addView(button("Play in DJ",()->freshAction(source->actions.play(source,true))),new LinearLayout.LayoutParams(0,-2,1));
            if(!readOnly)controls.addView(button("Edit",()->freshAction(actions::edit)),new LinearLayout.LayoutParams(0,-2,1));
            controls.addView(button("Manage",()->freshAction(actions::manage)),new LinearLayout.LayoutParams(0,-2,1));
            body.addView(controls); note=new TextView(activity);note.setTextColor(colors.muted);note.setPadding(0,dp(8),0,dp(8));
            note.setAccessibilityLiveRegion(android.view.View.ACCESSIBILITY_LIVE_REGION_POLITE);
            LinearLayout tools=new LinearLayout(activity);
            tools.addView(button("Refresh songs",this::load),new LinearLayout.LayoutParams(0,-2,1));
            if(list.has(PhoneSourcePlaylists.FIELD))tools.addView(button("Imported positions",()->PhoneSourcePlaylists.show(activity,list)),new LinearLayout.LayoutParams(0,-2,1));
            if(!readOnly&&!smart())tools.addView(button("Add song",this::add),new LinearLayout.LayoutParams(0,-2,1));
            if(list.has("_sync_envelope"))tools.addView(button("Choose offline songs",this::chooseOfflineSongs),new LinearLayout.LayoutParams(0,-2,1));
            songs=new ListView(activity);LinearLayout details=new LinearLayout(activity);details.setOrientation(LinearLayout.VERTICAL);details.addView(note);
            if(readOnly){
                JSONObject source=list.optJSONObject("_sync_envelope");
                String owner=source.optString("owner_name","").trim();
                TextView explanation=new TextView(activity);
                explanation.setTextColor(colors.muted);
                explanation.setText(owner.isEmpty()||source.isNull("owner_name")
                    ?"Another device owns this playlist. Make a copy to change it."
                    :"This is "+owner+"’s playlist. Make a copy to change it.");
                details.addView(explanation);
                details.addView(button("Copy to my playlists",this::copyPlaylist));
            }
            details.addView(tools);songs.addHeaderView(details,null,false);songs.setAdapter(adapter);body.addView(songs,new LinearLayout.LayoutParams(-1,0,1));
            dialog=new AlertDialog.Builder(activity).setTitle(list.optString("name")).setView(body).setNegativeButton("Close",null).create();
            dialog.setOnDismissListener(d->close());
        }
        int dp(int n){return Math.round(n*activity.getResources().getDisplayMetrics().density);}
        void copyPlaylist(){freshAction(source->PlaylistSyncUi.copyToMyPlaylists(activity,source,dialog::dismiss));}
        void chooseOfflineSongs(){
            try {
                if(savedOnly||rows.length()==0)throw new IllegalStateException("Connect to see all available songs before choosing downloads.");
                JSONObject source=latest();
                if(!rowsDocument.equals(source.getJSONObject("_sync_envelope").getJSONObject("document").toString()))
                    throw new IllegalStateException("This playlist changed. Refresh the songs and try again.");
                Map<String,String> choices=new LinkedHashMap<>();
                for(int index=0;index<rows.length();index++){
                    JSONObject row=rows.getJSONObject(index);
                    if(!row.optBoolean("included")||row.optBoolean("unavailable"))continue;
                    String key=row.getJSONObject("reference").getString("track_key");
                    String artist=row.optString("artist","");
                    choices.putIfAbsent(key,row.getString("title")+(artist.isEmpty()?"":" · "+artist));
                }
                if(choices.isEmpty())throw new IllegalStateException("No songs are available to download.");
                List<String> keys=new ArrayList<>(choices.keySet());
                Set<String> skipped=LibraryOffline.skippedSongs(activity,source);
                boolean[] checks=new boolean[keys.size()];
                for(int i=0;i<checks.length;i++)checks[i]=!skipped.contains(keys.get(i));
                AlertDialog picker=new AlertDialog.Builder(activity).setTitle("Choose songs to download")
                    .setMultiChoiceItems(choices.values().toArray(new String[0]),checks,(d,index,on)->checks[index]=on)
                    .setPositiveButton("Download selected",null).setNegativeButton("Cancel",null).create();
                picker.setOnShowListener(d->picker.getButton(AlertDialog.BUTTON_POSITIVE).setOnClickListener(v->{
                    try {
                        if(closed||!PlaylistSyncModel.equal(source.getJSONObject("_sync_envelope"),
                                latest().getJSONObject("_sync_envelope")))
                            throw new IllegalStateException("This playlist changed. Refresh the songs and try again.");
                        int selected=0;
                        for(int index=0;index<checks.length;index++){
                            if(checks[index]){skipped.remove(keys.get(index));selected++;}
                            else skipped.add(keys.get(index));
                        }
                        if(selected==0)throw new IllegalStateException("Choose at least one song to download.");
                        LibraryOffline.startSelected(activity,source,skipped);
                        picker.dismiss();
                    }catch(Exception failure){error(failure);}
                }));
                picker.show();
            }catch(Exception failure){error(failure);}
        }
        boolean smart(){return list.has("_sync_envelope")?"smart".equals(list.optJSONObject("_sync_envelope").optString("kind")):list.optBoolean("smart");}
        JSONObject document()throws Exception{return list.has("_sync_envelope")?list.getJSONObject("_sync_envelope").getJSONObject("document"):list;}
        Button button(String text,Runnable run){Button button=new Button(activity);button.setText(text);button.setAllCaps(false);button.setMinWidth(0);button.setMinimumWidth(0);button.setMinHeight(dp(48));button.setTextColor(Chrome.ink(colors,false));button.setBackground(Chrome.button(colors,false));button.setOnClickListener(v->{try{run.run();}catch(Exception error){error(error);}});return button;}
        void show(){dialog.show();dialog.getButton(AlertDialog.BUTTON_NEGATIVE).setAllCaps(false);dialog.getWindow().setLayout(-1,-1);activity.getApplication().registerActivityLifecycleCallbacks(this);localPreferences.registerOnSharedPreferenceChangeListener(localChanged);PlaylistSync.listen(changed);load();}
        void close(){if(closed)return;closed=true;generation++;projectionGeneration++;PlaylistSync.unlisten(changed);localPreferences.unregisterOnSharedPreferenceChangeListener(localChanged);activity.getApplication().unregisterActivityLifecycleCallbacks(this);work.shutdownNow();projectionWork.shutdownNow();if(dialog.isShowing())dialog.dismiss();}
        public void onActivityCreated(Activity owner,Bundle state){} public void onActivityStarted(Activity owner){} public void onActivityResumed(Activity owner){} public void onActivityPaused(Activity owner){} public void onActivityStopped(Activity owner){} public void onActivitySaveInstanceState(Activity owner,Bundle state){}
        public void onActivityDestroyed(Activity owner){if(owner==activity)close();}
        void freshAction(java.util.function.Consumer<JSONObject> action){try{list=latest();action.accept(list);}catch(Exception error){error(error);}}
        boolean current(long token){return !closed&&!activity.isFinishing()&&!activity.isDestroyed()&&generation==token;}
        void error(Exception error){note.setText(PlainError.message(error));Toast.makeText(activity,PlainError.message(error),Toast.LENGTH_LONG).show();}
        JSONObject latest()throws Exception {
            if(list.has("_sync_envelope"))return PlaylistSync.current(activity,list);
            JSONArray lists=PhonePlaylists.local(activity);
            for(int index=0;index<lists.length();index++){JSONObject row=lists.getJSONObject(index);if(list.getString("id").equals(row.optString("id"))&&list.optString("_sync_binding").equals(row.optString("_sync_binding")))return row;}
            throw new IllegalStateException("This playlist is no longer saved; reopen Library");
        }
        void changed(){if(closed)return;try{list=latest();if(metadata!=null)display();}catch(Exception error){error(error);}}
        void load(){
            final long token=++generation;note.setText("Loading songs…");
            try{list=latest();}catch(Exception error){error(error);return;}
            final JSONObject captured;try{captured=new JSONObject(list.toString());}catch(Exception error){error(error);return;}
            work.execute(()->{
                try{
                    if(!captured.has("_sync_envelope")){
                        JSONObject found=local(captured);main.post(()->{if(current(token)){metadata=found;savedOnly=false;try{list=latest();display();}catch(Exception error){error(error);}}});return;
                    }
                    JSONObject state=PlaylistSync.stateFor(activity,captured),saved=null,offline=null;
                    try{saved=PlaylistContentsCache.read(activity,captured,state);}catch(Exception invalid){main.post(()->{if(current(token))note.setText("Saved song labels could not be read. Fetching the server list; saved edits are kept.");});}
                    try{offline=LibraryOffline.contents(activity,captured);}catch(Exception invalid){main.post(()->{if(current(token))note.setText("Downloaded song details are unavailable. Fetching the server list; audio files are kept.");});}
                    Set<String> downloadedKeys=new HashSet<>();if(offline!=null){JSONArray items=offline.getJSONArray("tracks");for(int index=0;index<items.length();index++)downloadedKeys.add(items.getJSONObject(index).getJSONObject("reference").getString("track_key"));}
                    main.post(()->{if(current(token))this.downloadedKeys=downloadedKeys;});
                    boolean downloaded=false;if(saved==null){saved=offline;downloaded=saved!=null;}
                    if(saved!=null){final JSONObject previous=saved;final boolean partial=downloaded;main.post(()->{if(current(token)){metadata=previous;savedOnly=true;try{display();note.setText(partial?"Downloaded songs shown. Connecting for the complete song list…":"Saved song list shown. Connecting for current songs…");}catch(Exception error){error(error);}}});}
                    JSONObject found=PlaylistSync.contents(activity,captured,()->current(token));
                    main.post(()->{if(current(token)){metadata=found;savedOnly=false;try{list=latest();display();}catch(Exception error){error(error);}}});
                }catch(Exception error){main.post(()->{if(current(token)){if(metadata==null)error(error);else note.setText("Saved songs shown · "+PlainError.message(error)+". Your checkbox edits are saved on this phone and sync when connected.");}});}
            });
        }
        JSONObject local(JSONObject source)throws Exception {
            JSONObject rules=new JSONObject(source.toString());if(source.optBoolean("smart"))rules.put("excluded",new JSONArray());
            List<MediaItem> items=PhonePlaylists.tracks(activity,rules);JSONArray entries=new JSONArray();
            for(MediaItem item:items){String title=item.mediaMetadata.title==null?"":item.mediaMetadata.title.toString();
                entries.put(new JSONObject().put("reference",new JSONObject().put("track_key",item.mediaId))
                    .put("title",PlaylistContentsData.title(title,"")).put("artist",item.mediaMetadata.artist==null?"":item.mediaMetadata.artist.toString())
                    .put("duration",duration(item)).put("included",true).put("downloaded",true));}
            return new JSONObject().put("tracks",entries);
        }
        Object duration(MediaItem item){JSONObject preparation=DjEngine.preparation(item),analysis=preparation.optJSONObject("analysis");double seconds=analysis==null?Double.NaN:analysis.optDouble("duration",Double.NaN);return Double.isFinite(seconds)&&seconds>=0?seconds:JSONObject.NULL;}
        void display()throws Exception {
            if(metadata==null||closed)return;
            final JSONObject capturedList=new JSONObject(list.toString()),capturedDocument=new JSONObject(document().toString()),capturedMetadata=metadata;
            final boolean smart=smart(),server=list.has("_sync_envelope"),cached=savedOnly;final Set<String> downloaded=new HashSet<>(downloadedKeys);
            final long token=++projectionGeneration,loadGeneration=generation;
            projectionWork.execute(()->{try{
                JSONArray projected;
                if(server)projected=PlaylistContentsData.rows(capturedMetadata,capturedDocument,smart);
                else if(smart){
                    projected=new JSONArray();JSONArray source=capturedMetadata.getJSONArray("tracks");Set<String> excluded=PlaylistContentsEdits.excludedSet(capturedDocument);
                    for(int index=0;index<source.length();index++){JSONObject row=new JSONObject(source.getJSONObject(index).toString());row.put("included",!excluded.contains(row.getJSONObject("reference").getString("track_key")));projected.put(row);}
                }else{
                    Map<String,JSONObject> known=new HashMap<>();JSONArray source=capturedMetadata.getJSONArray("tracks");for(int index=0;index<source.length();index++){JSONObject row=source.getJSONObject(index);known.put(row.getJSONObject("reference").getString("track_key"),row);}
                    projected=new JSONArray();JSONArray ids=capturedDocument.getJSONArray("songs");for(int index=0;index<ids.length();index++){String id=ids.getString(index);JSONObject found=known.get(id);JSONObject row=found==null?new JSONObject().put("title","Unavailable song").put("artist","").put("duration",JSONObject.NULL).put("downloaded",false):new JSONObject(found.toString());row.put("reference",new JSONObject().put("track_key",id)).put("included",true).put("entry_index",index);projected.put(row);}
                }
                int included=0;for(int index=0;index<projected.length();index++){JSONObject row=projected.getJSONObject(index);if(server)row.put("downloaded",downloaded.contains(row.getJSONObject("reference").getString("track_key")));if(row.getBoolean("included"))included++;}
                final JSONArray ready=projected;
                final String rowContent=ready.toString(), documentContent=capturedDocument.toString();
                final String status=ready.length()+" songs · "+included+" included"+(cached?" · saved song list":"")
                    +(capturedList.optBoolean("_sync_pending")?" · edits waiting to sync":"")
                    +(readOnly?"":smart?". Uncheck to exclude from this playlist.":". Hold a song to drag it; tap for move or remove.");
                main.post(()->{
                    if(!current(loadGeneration)||token!=projectionGeneration)return;
                    rowsDocument=documentContent;
                    // A sync status update can arrive during a tap. Keep the
                    // same checkbox attached when the visible songs agree.
                    if(!renderedRows.equals(rowContent)){
                        int first=songs.getFirstVisiblePosition();
                        android.view.View child=songs.getChildAt(0);
                        int top=child==null?0:child.getTop();
                        rows=ready;
                        renderedRows=rowContent;
                        adapter.notifyDataSetChanged();
                        songs.setSelectionFromTop(first,top);
                    }
                    if(!status.contentEquals(note.getText()))note.setText(status);
                });
            }catch(Exception error){main.post(()->{if(current(loadGeneration)&&token==projectionGeneration)error(error);});}});
        }
        void save(JSONObject expected,JSONObject next)throws Exception {
            JSONObject fresh=latest(),visible=fresh.has("_sync_envelope")?fresh.getJSONObject("_sync_envelope").getJSONObject("document"):fresh;
            if(!visible.toString().equals(expected.toString()))throw new IllegalStateException("Playlist changed on another screen. Refresh songs before editing.");
            if(fresh.has("_sync_envelope"))PlaylistSync.saved(activity,fresh,next);else PhonePlaylists.save(activity,next);
            list=latest();display();
        }
        void include(JSONObject row,boolean checked){try{JSONObject before=document();save(before,PlaylistContentsEdits.include(before,row.getJSONObject("reference").getString("track_key"),checked));}catch(Exception error){error(error);adapter.notifyDataSetChanged();}}
        void move(int from,int to,String expected){try{JSONObject before=document();if(!before.toString().equals(expected))throw new IllegalStateException("Playlist changed; drag the song again");save(before,PlaylistContentsEdits.move(before,from,to));}catch(Exception error){error(error);}}
        void options(int index){try{JSONObject row=rows.getJSONObject(index);String expected=rowsDocument;new AlertDialog.Builder(activity).setTitle(row.getString("title")).setItems(new String[]{"Move up","Move down","Remove from playlist"},(d,choice)->{try{JSONObject before=document();if(!expected.equals(before.toString()))throw new IllegalStateException("Playlist changed; reopen the song actions");if(choice==2)save(before,PlaylistContentsEdits.remove(before,index));else{int to=index+(choice==0?-1:1);if(to>=0&&to<rows.length())move(index,to,before.toString());}}catch(Exception error){error(error);}}).setNegativeButton("Cancel",null).show();}catch(Exception error){error(error);}}
        void add(){try{
            if(list.has("_sync_envelope")){PlaylistSyncSongPicker.show(activity,PlaylistSync.stateFor(activity,list),"Add song",reference->{JSONObject before=document(),next=new JSONObject(before.toString());next.getJSONArray("tracks").put(reference);save(before,next);load();});}
            else {List<MediaItem> items=LibraryStore.read(activity);String[] labels=new String[items.size()];for(int index=0;index<items.size();index++){MediaItem item=items.get(index);labels[index]=PlaylistContentsData.title(item.mediaMetadata.title==null?"":item.mediaMetadata.title.toString(),"")+" · "+(item.mediaMetadata.artist==null?"":item.mediaMetadata.artist);}
                new AlertDialog.Builder(activity).setTitle("Add song").setItems(labels,(d,index)->{try{JSONObject before=document(),next=new JSONObject(before.toString());next.getJSONArray("songs").put(items.get(index).mediaId);save(before,next);load();}catch(Exception error){error(error);}}).setNegativeButton("Cancel",null).show();}
        }catch(Exception error){error(error);}}
        final class Rows extends BaseAdapter {
            public int getCount(){return rows.length();}public Object getItem(int position){return rows.optJSONObject(position);}public long getItemId(int position){return position;}
            public android.view.View getView(int position,android.view.View recycled,ViewGroup parent){
                LinearLayout row=new LinearLayout(activity);row.setGravity(Gravity.CENTER_VERTICAL);row.setPadding(0,dp(4),0,dp(4));row.setMinimumHeight(dp(64));
                try{JSONObject song=rows.getJSONObject(position);song.getJSONObject("reference").getString("track_key");
                    if(smart()&&!readOnly){CheckBox check=new CheckBox(activity);check.setMinWidth(dp(48));check.setMinHeight(dp(48));check.setChecked(song.getBoolean("included"));check.setContentDescription("Include "+song.getString("title")+" in this playlist");check.setOnCheckedChangeListener((button,checked)->include(song,checked));row.addView(check);}
                    TextView title=new TextView(activity);String name=PlaylistContentsData.title(song.getString("title"),song.getJSONObject("reference").optString("relative_path"));String artist=song.isNull("artist")?"":song.optString("artist","");double seconds=song.optDouble("duration",Double.NaN);String length=Double.isFinite(seconds)?String.format(java.util.Locale.ROOT," · %d:%02d",(int)seconds/60,(int)seconds%60):" · Length unknown";
                    title.setText(name+"\n"+artist+length+"\n"+(song.optBoolean("downloaded")?"Downloaded":song.optBoolean("unavailable")?"Unavailable":"Not downloaded"));title.setTextColor(song.optBoolean("included")?colors.text:colors.muted);title.setTextSize(15);title.setPadding(dp(6),dp(4),dp(6),dp(4));row.addView(title,new LinearLayout.LayoutParams(0,-2,1));
                    if(!smart()&&!readOnly){row.setContentDescription(name+". Hold to reorder. Tap for playlist actions.");row.setOnClickListener(v->options(position));row.setOnLongClickListener(v->{try{v.startDragAndDrop(ClipData.newPlainText("playlist song",""),new android.view.View.DragShadowBuilder(v),new Drag(position,rowsDocument),0);return true;}catch(Exception error){error(error);return false;}});
                        row.setOnDragListener((v,event)->{if(!(event.getLocalState() instanceof Drag))return false;if(event.getAction()==DragEvent.ACTION_DROP){Drag drag=(Drag)event.getLocalState();move(drag.index,position,drag.document);}return true;});}
                }catch(Exception error){TextView failed=new TextView(activity);failed.setText("Song details unavailable");row.addView(failed);}
                return row;
            }
        }
    }
}
