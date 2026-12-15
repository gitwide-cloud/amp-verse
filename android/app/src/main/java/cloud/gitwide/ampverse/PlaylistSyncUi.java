package cloud.gitwide.ampverse;

import android.app.*;
import android.widget.*;
import androidx.media3.common.MediaItem;
import java.util.*;
import org.json.*;

/** Explicit binding/review UI. Open editors own copies; incoming changes never overwrite those drafts. */
final class PlaylistSyncUi {
    private static void error(Activity a,Exception e){Toast.makeText(a,e.getMessage()==null?"Playlist operation failed":e.getMessage(),Toast.LENGTH_LONG).show();}
    static void authorize(Activity a,String base,String password,String server,String library){
        new AlertDialog.Builder(a).setTitle("Enable saved-playlist sync?").setMessage("Use this authorized host for normal and Smart Playlists? Saved edits synchronize automatically while AMP Verse is running and after reopening. Missing phone music is uploaded once for backup and server analysis. Existing originals are kept, and current playback is unchanged. An optional configured access code is encrypted in Android Keystore. Open LAN servers need no code. Other discovered stations cannot change this binding.\n\n"+base).setPositiveButton("Enable",(d,n)->{java.util.concurrent.ExecutorService work=java.util.concurrent.Executors.newSingleThreadExecutor();work.execute(()->{try{PlaylistSync.enable(a,base,password,server,library);a.runOnUiThread(()->Toast.makeText(a,"Sync enabled; checking saved playlists and missing phone music.",Toast.LENGTH_LONG).show());}catch(Exception e){a.runOnUiThread(()->error(a,e));}finally{work.shutdown();}});}).setNegativeButton("Cancel",null).show();
    }
    static void settings(Activity a){
        boolean on;try{on=PlaylistSync.enabled(a);}catch(Exception error){on=false;}final boolean enabled=on;
        new AlertDialog.Builder(a).setTitle("Playlist sync").setMessage((enabled?"Playlist sync is on.":"Playlist sync is paused.")+"\n\nSync keeps your saved server playlists up to date across devices. Missing phone music is backed up to this collection and saved playlist changes are synchronized. Use Download offline on a playlist card to save its songs and analysis on this phone. Saved playlist cards may be cached and do not mean the server is connected.\n\n"+PlaylistSync.status)
            .setPositiveButton(enabled?"Pause syncing":"Resume syncing",(d,n)->{try{if(enabled)PlaylistSync.pause(a);else PlaylistSync.resume(a);}catch(Exception e){error(a,e);}})
            .setNeutralButton("Choose server",(d,n)->chooseServer(a))
            .setNegativeButton("Close",null).show();
    }
    static void libraryOpened(Activity a){PlaylistSync.onForeground(a);}
    static void chooseServer(Activity a){
        ScrollView scroll=new ScrollView(a);
        AlertDialog chooser=new AlertDialog.Builder(a).setTitle("Library servers").setView(scroll).setNegativeButton("Close",null).create();
        scroll.addView(new SavedServersView(a,new Appearance(a),"library",record->{
            java.util.concurrent.ExecutorService worker=java.util.concurrent.Executors.newSingleThreadExecutor();
            worker.execute(()->{try{LibraryDiscovery.Host host=LibraryDiscovery.paired(record.getString("base"),record.getString("id"),record.getString("library_id"),LibraryDiscovery::probe);a.runOnUiThread(()->{if(chooser.isShowing())connectLibrary(a,host,chooser);});}catch(Exception failure){a.runOnUiThread(()->error(a,failure));}finally{worker.shutdown();}});
        }));chooser.setOnShowListener(d->chooser.getButton(AlertDialog.BUTTON_NEGATIVE).setAllCaps(false));chooser.show();
    }
    private static void connectLibrary(Activity a,LibraryDiscovery.Host host,AlertDialog chooser){
        java.util.concurrent.ExecutorService worker=java.util.concurrent.Executors.newSingleThreadExecutor();worker.execute(()->{try{
            if(PlaylistSync.reconnectPaired(a,host)){a.runOnUiThread(()->libraryConnected(a,chooser));return;}
            if(!host.passwordRequired){PlaylistSync.enable(a,host.base,"",host.server,host.library);a.runOnUiThread(()->libraryConnected(a,chooser));return;}
            a.runOnUiThread(()->{if(!chooser.isShowing()||a.isFinishing())return;EditText password=new EditText(a);password.setSingleLine(true);password.setInputType(android.text.InputType.TYPE_CLASS_TEXT|android.text.InputType.TYPE_TEXT_VARIATION_PASSWORD);password.setHint("Configured server password");new AlertDialog.Builder(a).setTitle("Connect Library · "+host.name).setMessage("This Library server requires its configured password.").setView(password).setPositiveButton("Connect Library",(d,n)->enableLibrary(a,host,password.getText().toString(),chooser)).setNegativeButton("Cancel",null).show();});
        }catch(Exception e){a.runOnUiThread(()->error(a,e));}finally{worker.shutdown();}});
    }
    private static void enableLibrary(Activity a,LibraryDiscovery.Host host,String password,AlertDialog chooser){java.util.concurrent.ExecutorService worker=java.util.concurrent.Executors.newSingleThreadExecutor();worker.execute(()->{try{PlaylistSync.enable(a,host.base,password,host.server,host.library);a.runOnUiThread(()->libraryConnected(a,chooser));}catch(Exception e){a.runOnUiThread(()->error(a,e));}finally{worker.shutdown();}});}
    private static void libraryConnected(Activity a,AlertDialog chooser){if(a.isFinishing())return;chooser.dismiss();Toast.makeText(a,"Library connected · checking saved playlists",Toast.LENGTH_LONG).show();}
    private static final String[] VISIBILITY={"private","unlisted","public"};
    private static final String[] VISIBILITY_LABELS={"Private · hidden from other devices", "Unlisted · others can see the name", "Public · paired devices can open it"};
    interface CreatePlaylist {void save(String name,String visibility)throws Exception;}

    static void create(Activity a,boolean smart){
        newPlaylist(a,smart,(name,visibility)->PlaylistSync.create(a,smart,name,visibility));
    }

    static void newPlaylist(Activity a,boolean smart,CreatePlaylist create){
        LinearLayout form=new LinearLayout(a);
        form.setOrientation(LinearLayout.VERTICAL);
        EditText name=new EditText(a);
        name.setHint("Playlist name");
        name.setSingleLine(true);
        form.addView(name);
        Spinner visibility=new Spinner(a);
        visibility.setAdapter(new ArrayAdapter<>(a,android.R.layout.simple_spinner_dropdown_item,VISIBILITY_LABELS));
        android.content.SharedPreferences settings=a.getSharedPreferences("phone-playlists",0);
        int remembered=Arrays.asList(VISIBILITY).indexOf(settings.getString("default_visibility","unlisted"));
        visibility.setSelection(remembered<0?1:remembered);
        form.addView(visibility);
        AlertDialog dialog=new AlertDialog.Builder(a).setTitle(smart?"New Smart Playlist":"New playlist")
            .setView(form).setPositiveButton("Create",null).setNegativeButton("Cancel",null).create();
        dialog.setOnShowListener(shown->dialog.getButton(AlertDialog.BUTTON_POSITIVE).setOnClickListener(button->{
            String value=name.getText().toString().trim();
            if(value.isEmpty()){name.setError("Enter a playlist name");return;}
            String selected=VISIBILITY[visibility.getSelectedItemPosition()];
            try{
                create.save(value,selected);
                settings.edit().putString("default_visibility",selected).apply();
                dialog.dismiss();
            }catch(Exception failure){error(a,failure);}
        }));
        dialog.show();
    }
    static void publishLocal(Activity a,JSONObject list){PlaylistSyncPublishUi.show(a,list);}
    static void changeVisibility(Activity a, JSONObject list) {
        JSONObject envelope=list.optJSONObject("_sync_envelope");
        int current=envelope==null?2:Math.max(0,Arrays.asList(VISIBILITY).indexOf(envelope.optString("visibility","public")));
        new AlertDialog.Builder(a).setTitle("Who can see this playlist?")
            .setSingleChoiceItems(VISIBILITY_LABELS,current,(dialog,choice)->{
                dialog.dismiss();
                if(choice==current)return;
                java.util.concurrent.ExecutorService worker=java.util.concurrent.Executors.newSingleThreadExecutor();
                worker.execute(()->{
                    try{
                        PlaylistSync.changeVisibility(a.getApplicationContext(),list,VISIBILITY[choice]);
                        a.runOnUiThread(()->Toast.makeText(a,"Playlist visibility saved",Toast.LENGTH_SHORT).show());
                    }catch(Exception failure){a.runOnUiThread(()->error(a,failure));}
                    finally{worker.shutdown();}
                });
            }).setNegativeButton("Cancel",null).show();
    }
    static void copyToMyPlaylists(Activity a,JSONObject list,Runnable done){
        try{
            String name=PlaylistSync.copyToMine(a,list);
            Toast.makeText(a,"Copied as “"+name+"”",Toast.LENGTH_SHORT).show();
            done.run();
        }catch(Exception error){error(a,error);}
    }
    static void edit(Activity a,JSONObject list,Runnable play){
        try{PlaylistSync.requireEditable(a,list);
            JSONObject original=PlaylistSyncModel.copy(list),envelope=original.getJSONObject("_sync_envelope"),document=PlaylistSyncModel.copy(envelope.getJSONObject("document"));
            LinearLayout form=new LinearLayout(a);form.setOrientation(LinearLayout.VERTICAL);form.setPadding(20,10,20,10);ScrollView scroll=new ScrollView(a);scroll.addView(form);EditText name=new EditText(a);name.setText(document.getString("name"));form.addView(name);
            TextView note=new TextView(a);note.setText("Saved server playlist · changes use its captured revision. Missing references remain saved. Current audio is unchanged.");form.addView(note);Button listen=new Button(a);listen.setText("Play saved playlist");listen.setOnClickListener(v->play.run());form.addView(listen);
            if(envelope.getString("kind").equals("normal")){
                Button order=new Button(a);order.setText("Reorder or remove songs");order.setOnClickListener(v->order(a,document));form.addView(order);
                Button add=new Button(a);add.setText("Add songs from server");add.setOnClickListener(v->add(a,original,document));form.addView(add);
                Button map=new Button(a);map.setText("Match server songs to phone files");map.setOnClickListener(v->map(a,original));form.addView(map);
            }else{
                TextView rulesNote=new TextView(a);rulesNote.setText("Choose genres and filters, mixing style and energy. Your saved music sources stay unchanged. Save playlist applies your edits across synced devices.");form.addView(rulesNote);
                Spinner style=new Spinner(a);style.setAdapter(new ArrayAdapter<>(a,android.R.layout.simple_spinner_dropdown_item,new String[]{"steady","hype","chill"}));style.setSelection(Arrays.asList("steady","hype","chill").indexOf(document.optString("style","steady")));form.addView(style);
                EditText energy=new EditText(a);energy.setHint("Target energy 1–10; blank = Auto");energy.setInputType(8194);energy.setText(document.isNull("target_energy")?"":String.valueOf(document.optDouble("target_energy")));form.addView(energy);
                form.setTag(new Object[]{style,energy});
                Button rules=new Button(a);rules.setText("Genres & filters");rules.setAllCaps(false);rules.setOnClickListener(v->new PhoneSmartEditor(a,new Appearance(a),document).showFiltersOnly());form.addView(rules);
                Button map=new Button(a);map.setText("Match server catalog to phone files");map.setOnClickListener(v->map(a,original));form.addView(map);
            }
            AlertDialog dialog=new AlertDialog.Builder(a).setTitle("Edit server playlist").setView(scroll).setPositiveButton("Save playlist",null).setNeutralButton("Review conflict",(d,n)->review(a,original)).setNegativeButton("Cancel",null).create();
            dialog.setOnShowListener(v->dialog.getButton(-1).setOnClickListener(b->{try{String value=name.getText().toString().trim();if(value.isEmpty())throw new IllegalArgumentException("Enter a playlist name");document.put("name",value);if(envelope.getString("kind").equals("smart")){Object[] fields=(Object[])form.getTag();document.put("style",((Spinner)fields[0]).getSelectedItem().toString());String text=((EditText)fields[1]).getText().toString().trim();if(text.isEmpty())document.put("target_energy",JSONObject.NULL);else{double target=Double.parseDouble(text);if(!Double.isFinite(target)||target<1||target>10)throw new IllegalArgumentException("Energy must be 1–10");document.put("target_energy",target);}}PlaylistSync.saved(a,original,document);dialog.dismiss();}catch(Exception e){error(a,e);}}));dialog.show();
        }catch(Exception e){error(a,e);}
    }
    private static void order(Activity a,JSONObject document){try{JSONArray tracks=document.getJSONArray("tracks");String[] labels=new String[tracks.length()];for(int i=0;i<labels.length;i++)labels[i]=(i+1)+". "+PlaylistContentsData.title("",tracks.getJSONObject(i).getString("relative_path"));new AlertDialog.Builder(a).setTitle("All saved references, including missing files").setItems(labels,(d,n)->new AlertDialog.Builder(a).setItems(new String[]{"Move up","Move down","Remove reference"},(x,op)->{try{List<JSONObject> refs=new ArrayList<>();for(int i=0;i<tracks.length();i++)refs.add(tracks.getJSONObject(i));if(op==0&&n>0)Collections.swap(refs,n,n-1);if(op==1&&n+1<refs.size())Collections.swap(refs,n,n+1);if(op==2)refs.remove(n);document.put("tracks",new JSONArray(refs));order(a,document);}catch(Exception e){error(a,e);}}).show()).setNegativeButton("Done",null).show();}catch(Exception e){error(a,e);}}
    private static void add(Activity a,JSONObject list,JSONObject document){try{
        JSONObject state=PlaylistSync.stateFor(a,list);
        PlaylistSyncSongPicker.show(a,state,"Add an exact server song",reference->document.getJSONArray("tracks").put(reference));
    }catch(Exception e){error(a,e);}}
    private static void map(Activity a,JSONObject list){try{JSONObject state=PlaylistSync.stateFor(a,list),catalog=state.getJSONObject("catalog");JSONObject all=PlaylistSyncModel.copy(catalog);JSONObject v=list.getJSONObject("_sync_envelope");if(v.getString("kind").equals("normal")){JSONArray refs=v.getJSONObject("document").getJSONArray("tracks");for(int i=0;i<refs.length();i++){JSONObject ref=refs.getJSONObject(i);all.put(ref.getString("track_key"),ref);}}List<String> ids=new ArrayList<>();Iterator<String> keys=all.keys();while(keys.hasNext())ids.add(keys.next());String[] names=new String[ids.size()];for(int i=0;i<names.length;i++)names[i]=all.getJSONObject(ids.get(i)).getString("relative_path");new AlertDialog.Builder(a).setTitle("Choose a server reference").setItems(names,(d,n)->{List<MediaItem> media=PlaylistSync.media(a);String[] titles=new String[media.size()];for(int i=0;i<titles.length;i++)titles[i]=String.valueOf(media.get(i).mediaMetadata.title);new AlertDialog.Builder(a).setTitle("Explicitly match its phone file").setItems(titles,(x,j)->{try{PlaylistSync.map(a,list,ids.get(n),media.get(j).mediaId);Toast.makeText(a,"Phone mapping saved; source files unchanged",Toast.LENGTH_SHORT).show();}catch(Exception e){error(a,e);}}).setNegativeButton("Cancel",null).show();}).setNegativeButton("Cancel",null).show();}catch(Exception e){error(a,e);}}
    private static void review(Activity a,JSONObject list){try{JSONObject s=PlaylistSync.stateFor(a,list),entry=s.getJSONObject("documents").getJSONObject(list.getJSONObject("_sync_envelope").getString("document_id"));if(!entry.has("blocked")){Toast.makeText(a,"No saved conflict for this playlist",Toast.LENGTH_LONG).show();return;}String current=entry.has("current")?entry.getJSONObject("current").getJSONObject("document").toString():"Unavailable";String desired=entry.has("desired")?entry.getJSONObject("desired").getJSONObject("document").toString():"Unavailable";new AlertDialog.Builder(a).setTitle("Review retained playlist versions").setMessage("Server:\n"+current+"\n\nSaved phone draft:\n"+desired+(entry.has("other_local_draft")?"\n\nOther retained phone draft:\n"+entry.getJSONObject("other_local_draft").getJSONObject("document").toString():"")+"\n\nKeeping the phone draft starts a NEW operation against this reviewed server revision. It does not retry an uncertain publication silently.").setPositiveButton("Use server",(d,n)->{try{PlaylistSync.review(a,list,true,entry.getJSONObject("current"));}catch(Exception e){error(a,e);}}).setNeutralButton("Keep reviewed phone draft",(d,n)->{try{PlaylistSync.review(a,list,false,entry.getJSONObject("current"));}catch(Exception e){error(a,e);}}).setNegativeButton("Later",null).show();}catch(Exception e){error(a,e);}}
}
