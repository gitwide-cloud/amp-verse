package cloud.gitwide.ampverse;
import android.app.*;
import android.os.*;
import android.widget.*;
import android.text.*;
import java.util.*;
import java.util.concurrent.*;
import org.json.*;

/** Read-only, debounced whole-server search. Only an explicit selection is cached. */
final class PlaylistSyncSongPicker {
    interface Choice {void selected(JSONObject reference)throws Exception;}
    static void show(Activity activity,JSONObject state,String title,Choice choice){new Picker(activity,state,title,choice,false).show();}
    static void showSaved(Activity activity,JSONObject state,Choice choice){new Picker(activity,state,"Add saved server songs",choice,true).show();}
    private static final class Picker {
        final Activity activity;final JSONObject captured;final Choice choice;boolean saved;
        final Handler main=new Handler(Looper.getMainLooper());
        final ScheduledExecutorService worker=Executors.newSingleThreadScheduledExecutor(r->{Thread t=new Thread(r,"amp-playlist-search");t.setDaemon(true);return t;});
        final ArrayList<String> ids=new ArrayList<>(),labels=new ArrayList<>();
        final EditText search;final TextView note;final ListView list;final ArrayAdapter<String> adapter;final AlertDialog dialog;
        volatile boolean closed;long generation;ScheduledFuture<?> scheduled;
        PlaylistSyncSearch.Cancel cancel=new PlaylistSyncSearch.Cancel();PlaylistSyncSearch.Result result;
        Picker(Activity activity,JSONObject state,String title,Choice choice,boolean saved){
            this.activity=activity;this.captured=state;this.choice=choice;this.saved=saved;
            LinearLayout body=new LinearLayout(activity);body.setOrientation(LinearLayout.VERTICAL);
            search=new EditText(activity);search.setSingleLine(true);search.setHint(saved?"Search songs known on this phone":"Search entire server library");body.addView(search);
            Switch savedMode=new Switch(activity);savedMode.setText("Use saved songs (offline)");savedMode.setChecked(saved);body.addView(savedMode);
            note=new TextView(activity);body.addView(note);list=new ListView(activity);body.addView(list,new LinearLayout.LayoutParams(-1,(int)(320*activity.getResources().getDisplayMetrics().density)));
            adapter=new ArrayAdapter<>(activity,android.R.layout.simple_list_item_1,labels);list.setAdapter(adapter);
            dialog=new AlertDialog.Builder(activity).setTitle(title).setMessage(saved?"Works offline. Only songs this phone already knows about are listed. Audio may still need downloading when you reconnect.":"Choose the exact song and version. Search does not publish a playlist.").setView(body).setNegativeButton("Cancel",null).create();
            dialog.setOnDismissListener(d->close());
            list.setOnItemClickListener((parent,view,index,id)->confirm(index));
            search.addTextChangedListener(new TextWatcher(){public void beforeTextChanged(CharSequence s,int start,int count,int after){}public void onTextChanged(CharSequence s,int start,int before,int count){query();}public void afterTextChanged(Editable e){}});
            savedMode.setOnCheckedChangeListener((v,on)->{this.saved=on;search.setHint(on?"Search songs known on this phone":"Search entire server library");dialog.setTitle(on?"Add saved server songs":title);dialog.setMessage(on?"Works offline. Only songs this phone already knows about are listed. Audio may still need downloading when you reconnect.":"Choose the exact song and version. Search does not publish a playlist.");query();});
        }
        void show(){dialog.show();query();}
        boolean current(long token,PlaylistSyncSearch.Cancel request){return !closed&&!activity.isFinishing()&&!activity.isDestroyed()&&generation==token&&!request.cancelled();}
        void close(){closed=true;generation++;cancel.cancel();if(scheduled!=null)scheduled.cancel(false);worker.shutdownNow();}
        void query(){
            if(closed)return;long token=++generation;cancel.cancel();cancel=new PlaylistSyncSearch.Cancel();final PlaylistSyncSearch.Cancel request=cancel;
            if(scheduled!=null)scheduled.cancel(false);result=null;ids.clear();labels.clear();adapter.notifyDataSetChanged();list.setEnabled(true);search.setEnabled(true);note.setText(saved?"Searching saved songs…":"Searching the selected server…");
            final boolean savedOnly=saved;
            String text=search.getText().toString().trim();
            scheduled=worker.schedule(()->{try{
                PlaylistSyncSearch.Result found=savedOnly?PlaylistSync.searchSavedCatalog(activity.getApplicationContext(),captured,text,request):PlaylistSync.searchCatalog(activity.getApplicationContext(),captured,text,request);
                main.post(()->{if(!current(token,request))return;try{result=found;Iterator<String> keys=found.entries.keys();while(keys.hasNext()){String key=keys.next();JSONObject ref=found.entries.getJSONObject(key);ids.add(key);labels.add(PlaylistContentsData.title(ref.optString("title"),ref.getString("relative_path"))+"\n"+ref.optString("artist",""));}adapter.notifyDataSetChanged();note.setText(found.total==0?(saved?"No matching saved songs. Connect to search the whole server library.":"No matching server songs. Try another title, artist, album or path."):"Showing "+ids.size()+" of "+found.total+(saved?" saved matches":" matches")+(found.total>200?". Refine the search to find the exact version.":". Choose explicitly; nothing is matched automatically."));}catch(Exception error){unavailable();}});
            }catch(Exception error){main.post(()->{if(current(token,request))unavailable();});}},300,TimeUnit.MILLISECONDS);
        }
        void unavailable(){note.setText(saved?"Saved songs unavailable. Reopen this playlist or reconnect to refresh its song list. Your edits are kept.":"Search unavailable. Check the connection or reconnect the selected server, then try again. No playlist was published.");}
        void confirm(int index){
            if(result==null||index<0||index>=ids.size()||closed)return;
            final long token=generation;final PlaylistSyncSearch.Result preview=result;final String key=ids.get(index);
            try{JSONObject ref=preview.entries.getJSONObject(key);
                new AlertDialog.Builder(activity).setTitle("Add this song copy?")
                    .setMessage(PlaylistContentsData.title(ref.optString("title"),ref.getString("relative_path"))+"\n"+ref.optString("artist","")+"\n\nLibrary location:\n"+ref.getString("relative_path"))
                    .setPositiveButton("Add song",(d,n)->{if(current(token,cancel)&&result==preview&&index<ids.size()&&key.equals(ids.get(index)))choose(index);})
                    .setNegativeButton("Cancel",null).show();
            }catch(Exception error){unavailable();}
        }
        void choose(int index){
            if(result==null||index<0||index>=ids.size()||closed)return;
            final long token=generation;final PlaylistSyncSearch.Cancel request=cancel;final PlaylistSyncSearch.Result selected=result;final String key=ids.get(index);
            list.setEnabled(false);search.setEnabled(false);note.setText("Verifying the selected reference…");
            worker.execute(()->{try{JSONObject reference=PlaylistSync.rememberSearchChoice(activity.getApplicationContext(),captured,selected,key,request);
                main.post(()->{if(!current(token,request))return;try{PlaylistSync.deliverSearchChoice(activity.getApplicationContext(),captured,request,()->{choice.selected(reference);return null;});dialog.dismiss();}catch(Exception error){list.setEnabled(true);search.setEnabled(true);note.setText("The song could not be added. If you changed servers, reopen the playlist. Your saved edits are kept.");}});
            }catch(Exception error){main.post(()->{if(current(token,request)){list.setEnabled(true);search.setEnabled(true);unavailable();}});}});
        }
    }
}
