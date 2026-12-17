package cloud.gitwide.ampverse;

import android.app.*;
import android.content.*;
import android.widget.*;
import androidx.media3.common.MediaItem;
import java.util.*;
import org.json.*;

final class PhoneLibraryPanel extends LinearLayout {
    interface Host {void play(List<MediaItem> items);default void dj(List<MediaItem> items,JSONObject rules){throw new IllegalStateException("Open the full app to send this playlist to DJ");}default void summary(int playlists,int offline,boolean synced){}}
    private final Activity activity;private final Appearance colors;private final Host host;
    PhoneLibraryPanel(Activity a,Appearance c,Host h){super(a);activity=a;colors=c;host=h;syncRefresh=()->{if(!activity.isFinishing())draw();};setOrientation(VERTICAL);draw();PlaylistSyncUi.libraryOpened(activity);}
    private TextView label(String text){TextView v=new TextView(activity);v.setText(text);v.setTextColor(colors.text);v.setTextSize(16);v.setPadding(8,12,8,12);return v;}
    private Button action(String text){Button b=new Button(activity);b.setText(text);b.setAllCaps(false);b.setMinHeight((int)(48*getResources().getDisplayMetrics().density));b.setMinWidth(0);b.setMinimumWidth(0);b.setPadding(dp(5),dp(6),dp(5),dp(6));b.setTextSize(14);b.setTextColor(Chrome.ink(colors,false));b.setBackground(Chrome.button(colors,false));return b;}
    private Button action(String text,Runnable run){Button b=action(text);b.setOnClickListener(v->{try{run.run();}catch(Exception error){error(error);}});return b;}
    private void error(Exception error){Toast.makeText(activity,PlainError.message(error),Toast.LENGTH_LONG).show();}
    private final Runnable syncRefresh;
    private int playlistCount;private boolean syncEnabled;private long offlineRevision=-1;
    private final Runnable downloadRefresh=()->{refreshDownloads(LibraryOffline.changedKeys());if(offlineRevision!=LibraryOffline.revision())updateSummary();};
    private final Map<String,LinearLayout> downloadCards=new LinkedHashMap<>();
    private final Map<String,JSONObject> downloadLists=new LinkedHashMap<>();
    private final java.util.concurrent.atomic.AtomicLong playEpoch=new java.util.concurrent.atomic.AtomicLong();
    private java.util.concurrent.ExecutorService playbackWorker;
    @Override protected void onAttachedToWindow(){super.onAttachedToWindow();PlaylistSync.listen(syncRefresh);LibraryOffline.listen(downloadRefresh);PlaylistSync.start(activity);refreshDownloads();}
    @Override protected void onDetachedFromWindow(){playEpoch.incrementAndGet();if(playbackWorker!=null)playbackWorker.shutdownNow();PlaylistSync.unlisten(syncRefresh);LibraryOffline.unlisten(downloadRefresh);super.onDetachedFromWindow();}
    private int dp(int n){return Math.round(n*getResources().getDisplayMetrics().density);}
    private LinearLayout card(){LinearLayout c=new LinearLayout(activity);c.setOrientation(VERTICAL);c.setPadding(dp(10),dp(10),dp(10),dp(10));c.setBackground(Chrome.panel(colors,false));LayoutParams p=new LayoutParams(-1,-2);p.setMargins(0,dp(8),0,0);addView(c,p);return c;}
    private void actionRow(LinearLayout parent,Button left,Button right){LinearLayout row=new LinearLayout(activity);LayoutParams a=new LayoutParams(0,-2,1);a.setMargins(0,dp(3),dp(3),dp(3));row.addView(left,a);LayoutParams b=new LayoutParams(0,-2,1);b.setMargins(dp(3),dp(3),0,dp(3));row.addView(right,b);parent.addView(row);}
    private void draw(){
        removeAllViews();downloadCards.clear();downloadLists.clear();
        try{
            JSONArray lists=PhonePlaylists.read(activity);PlaylistSync.addUnlistedCards(activity,lists);Map<String,MediaItem> artworkSongs=new HashMap<>();for(MediaItem song:LibraryStore.read(activity))artworkSongs.put(song.mediaId,song);TextView heading=label("Playlists · "+lists.length());heading.setTextSize(22);heading.setTypeface(null,android.graphics.Typeface.BOLD);addView(heading);
            boolean enabled=PlaylistSync.enabled(activity);playlistCount=lists.length();syncEnabled=enabled;
            LinearLayout sync=card();sync.setBackground(Chrome.highlighted(colors,enabled?colors.accent:colors.muted));
            TextView syncHeading=label(PlaylistSync.hasBinding(activity)?"Library sync · "+PlaylistSync.selectedName(activity):"Library sync");syncHeading.setTypeface(null,android.graphics.Typeface.BOLD);syncHeading.setCompoundDrawablesWithIntrinsicBounds(new CardIcon(activity,"server",colors.accent),null,null,null);syncHeading.setCompoundDrawablePadding(dp(10));sync.addView(syncHeading);
            TextView state=label(PlaylistSync.summary(activity));state.setTextSize(13);state.setTextColor(colors.muted);state.setAccessibilityLiveRegion(android.view.View.ACCESSIBILITY_LIVE_REGION_POLITE);sync.addView(state);
            actionRow(sync,action("Sync now",()->{try{if(!PlaylistSync.enabled(activity)){PlaylistSyncUi.settings(activity);return;}PlaylistSync.checkNow(activity);Toast.makeText(activity,"Checking playlists…",Toast.LENGTH_SHORT).show();}catch(Exception error){error(error);}}),action("Sync settings",()->PlaylistSyncUi.settings(activity)));
            boolean sharing=PlaylistSync.supportsSharing(activity);
            if(sharing)actionRow(sync,action("Playlist requests",()->PlaylistSharingUi.requests(activity)),
                action("Open playlist link",()->PlaylistSharingUi.openLink(activity)));
            LinearLayout create=card();
            Button server=action("+ Server playlist",()->PlaylistSyncUi.create(activity,false)),smartServer=action("+ Server Smart",()->PlaylistSyncUi.create(activity,true));server.setEnabled(enabled);smartServer.setEnabled(enabled);actionRow(create,server,smartServer);
            if(!enabled){TextView hint=label("Resume in Sync settings, or choose a server there.");hint.setTextSize(12);hint.setTextColor(colors.muted);create.addView(hint);}
            actionRow(create,action("+ Playlist",()->create(false)),action("+ Smart Playlist",()->create(true)));
            if(lists.length()==0){LinearLayout empty=card();empty.addView(label("Your playlists will appear here"));TextView note=label("Create a phone playlist or enable sync with your server. Original songs stay in place.");note.setTextColor(colors.muted);note.setTextSize(14);empty.addView(note);}
            for (LibraryPlaylistGroups.Group group : LibraryPlaylistGroups.group(
                    lists, PlaylistSync.pairedDevices(activity), DeviceKey.id(activity), DeviceKey.name(activity), PlaylistSync.selectedName(activity))) {
                LinearLayout deviceCard = card();
                TextView title = label(group.name);
                title.setTypeface(null, android.graphics.Typeface.BOLD);
                deviceCard.addView(title);
                if (group.playlists.isEmpty()) deviceCard.addView(label("No playlists to show"));
                for (JSONObject playlist : group.playlists) {
                    if(playlist.optBoolean("_unlisted")){
                        deviceCard.addView(label(playlist.getString("name")+" · Unlisted"));
                        if(sharing){
                            boolean asked=playlist.optBoolean("_request_pending");
                            Button request=action(asked?"Asked":"Request access");
                            request.setEnabled(!asked);
                            request.setContentDescription("Request access to "+playlist.getString("name"));
                            request.setOnClickListener(v->PlaylistSharingUi.ask(activity,playlist,()->{
                                request.setText("Asked");request.setEnabled(false);
                            }));
                            deviceCard.addView(request);
                        }
                    }else playlistCard(deviceCard, playlist, artworkSongs);
                }
            }

            updateSummary();
        }catch(Exception problem){error(problem);addView(label("Playlists could not be loaded. Your saved data is retained."));addView(action("Retry",this::draw));}
    }
    private void updateSummary(){offlineRevision=LibraryOffline.revision();host.summary(playlistCount,RadioOffline.albums(activity).size(),syncEnabled);}
    private void playlistCard(LinearLayout parent,JSONObject list,Map<String,MediaItem> artworkSongs)throws Exception{
        boolean server=list.has("_sync_envelope");LinearLayout c=new LinearLayout(activity);c.setOrientation(VERTICAL);c.setPadding(dp(4),dp(6),dp(4),dp(6));parent.addView(c,new LayoutParams(-1,-2));c.setTag("library-playlist-"+list.getString("id"));LinearLayout row=new LinearLayout(activity);row.setGravity(android.view.Gravity.CENTER_VERTICAL);c.addView(row);
        ImageButton cover=new ImageButton(activity);cover.setPadding(0,0,0,0);cover.setBackgroundColor(android.graphics.Color.TRANSPARENT);cover.setContentDescription("Open playlist "+list.optString("name"));cover.setOnClickListener(v->openContents(list));MediaItem first=null;JSONArray ids=list.optJSONArray("songs");if(ids!=null)for(int n=0;n<ids.length()&&first==null;n++)first=artworkSongs.get(ids.optString(n));Chrome.artwork(cover,first,server?0xff38d6df:colors.accent);cover.setImportantForAccessibility(android.view.View.IMPORTANT_FOR_ACCESSIBILITY_YES);LayoutParams art=new LayoutParams(dp(52),dp(52));art.setMargins(0,0,dp(8),0);row.addView(cover,art);
        String detail=server?(list.optBoolean("smart")?"Smart playlist":"Playlist"):(list.optBoolean("smart")?"Smart playlist":(ids==null?0:ids.length())+" songs");
        if(!server&&!list.optBoolean("smart")&&ids!=null){int available=0;for(int n=0;n<ids.length();n++)if(artworkSongs.containsKey(ids.optString(n)))available++;if(available<ids.length())detail+=" · "+available+" on this phone";}
        if(list.optBoolean("_phone_sync_copy")&&!list.optBoolean("_sync_blocked")&&!list.optBoolean("_sync_pending"))detail+=" · Synced";
        if(list.optBoolean("_sync_review"))detail+=" · Needs your review";
        else if(list.optBoolean("_sync_blocked"))detail+=" · Check sync settings";
        else if(list.optBoolean("_sync_pending"))detail+=" · Sync pending";
        LinearLayout titleColumn=new LinearLayout(activity);
        titleColumn.setOrientation(VERTICAL);
        row.addView(titleColumn,new LayoutParams(0,-2,1));
        Button name=action(list.optString("name"),()->openContents(list));
        name.setGravity(android.view.Gravity.START|android.view.Gravity.CENTER_VERTICAL);
        name.setTextSize(16);
        name.setMaxLines(2);
        name.setEllipsize(android.text.TextUtils.TruncateAt.END);
        name.setBackgroundColor(android.graphics.Color.TRANSPARENT);
        name.setOnLongClickListener(v->{menu(list);return true;});
        titleColumn.addView(name,new LayoutParams(-1,-2));
        TextView status=label((server?"On server":"On this phone")+" · "+detail);
        status.setPadding(dp(5),0,dp(5),dp(4));
        status.setTextColor(colors.muted);
        status.setTextSize(13);
        titleColumn.addView(status,new LayoutParams(-1,-2));
        Button play=action("▶",()->play(list));play.setTextColor(colors.accent);play.setContentDescription("Play playlist "+list.optString("name"));row.addView(play,new LayoutParams(dp(48),dp(52)));
        Button more=action("⋮",()->menu(list));more.setContentDescription("Playlist options for "+list.optString("name"));row.addView(more,new LayoutParams(dp(48),dp(52)));
        if(server){LinearLayout footer=new LinearLayout(activity);footer.setOrientation(VERTICAL);footer.setPadding(dp(60),dp(3),0,0);c.addView(footer);String key=LibraryOffline.key(list);downloadCards.put(key,footer);downloadLists.put(key,list);downloadState(footer,list);}
    }
    private void openContents(JSONObject list){
        if(list.optBoolean("_sync_review")){PlaylistSyncUi.review(activity,list);return;}
        PlaylistContentsUi.show(activity,colors,list,new PlaylistContentsUi.Actions(){
        public void play(JSONObject source,boolean dj){PhoneLibraryPanel.this.play(source,dj?1:0);}
        public void edit(JSONObject source){PhoneLibraryPanel.this.edit(source);}
        public void manage(JSONObject source){PhoneLibraryPanel.this.menu(source);}
        });
    }
    private void refreshDownloads(){refreshDownloads(downloadCards.keySet());}
    private void refreshDownloads(Set<String> keys){for(String key:keys)if(downloadCards.containsKey(key))try{downloadState(downloadCards.get(key),downloadLists.get(key));}catch(Exception e){error(e);}}
    private void downloadState(LinearLayout footer,JSONObject list)throws Exception{
        footer.removeAllViews();LibraryOffline.Job job=LibraryOffline.job(list);
        if(job!=null&&!job.done){
            LinearLayout row=new LinearLayout(activity);ProgressBar progress=new ProgressBar(activity,null,android.R.attr.progressBarStyleHorizontal);progress.setIndeterminate(job.total==0);progress.setMax(Math.max(1,job.total));progress.setProgress(job.completed);progress.setProgressTintList(android.content.res.ColorStateList.valueOf(colors.accent));row.addView(progress,new LayoutParams(0,dp(48),1));Button cancel=action("×",()->cancelDownload(list));cancel.setTextSize(24);cancel.setContentDescription("Cancel download "+list.optString("name"));cancel.setEnabled(!job.cancel.get());row.addView(cancel,new LayoutParams(dp(48),dp(48)));footer.addView(row);
            TextView state=label(job.cancel.get()?"Cancelling…":job.total==0?"Preparing download…":"Downloading · "+job.completed+" of "+job.total+" songs");state.setTextSize(14);state.setAccessibilityLiveRegion(android.view.View.ACCESSIBILITY_LIVE_REGION_POLITE);footer.addView(state);return;
        }
        JSONObject saved=LibraryOffline.saved(activity,list),partial=LibraryOffline.partial(activity,list);
        int fresh = saved == null ? 0 : OfflineFreshness.newOnServer(
                list, saved, saved.optBoolean("selected_songs_only") ? LibraryOffline.skippedSongs(activity, list) : Collections.emptySet());
        if(saved!=null){TextView ready=label(fresh>0?"✓ Downloaded · server has "+fresh+" new song"+(fresh==1?"":"s"):fresh<0?"✓ Downloaded · changed on the server":saved.optBoolean("selected_songs_only")?"✓ Selected songs downloaded":"✓ Downloaded · plays anywhere");ready.setTextColor(colors.background==0xfff1f3f9?0xff176b35:0xff82e6a6);ready.setTypeface(null,android.graphics.Typeface.BOLD);footer.addView(ready);LinearLayout row=new LinearLayout(activity);TextView size=label(saved.optInt("count")+" songs · "+android.text.format.Formatter.formatFileSize(activity,saved.optLong("bytes")));size.setTextSize(13);size.setTextColor(colors.muted);row.addView(size,new LayoutParams(0,-2,1));Button manage=action("Manage",()->manageOffline(list));manage.setContentDescription("Manage offline "+list.optString("name"));row.addView(manage);footer.addView(row);
            int waiting = saved.optInt("count") - saved.optInt("analysis_count");
            JSONArray removed = saved.optJSONArray("removed_keys");
            String last = saved.optString("last_download_change");
            if (removed != null && removed.length() > 0) {
                footer.addView(label(removed.length() == 1 ? "1 song removed from this download"
                        : removed.length() + " songs removed from this download"));
            } else if (!last.isEmpty() && (!last.equals("Up to date") || (fresh == 0 && waiting == 0))) {
                footer.addView(label("Last update · " + last));
            }
            if(waiting>0||fresh!=0){
            String message = "Update to get the latest songs.";
            if (waiting > 0) {
                message = "Analysis missing for " + waiting + (waiting == 1 ? " downloaded song." : " downloaded songs.");
                message += OfflineAnalysis.changed(saved, PlaylistSync.analysisStamp(list))
                        ? " Song details changed on the server. Update now to check these songs."
                        : " Update now to check for results.";
            }
            TextView pending = label(message);
            pending.setTextSize(13);pending.setTextColor(colors.muted);footer.addView(pending);Button update=action("Update now",()->startDownload(list));update.setTextColor(colors.accent);update.setContentDescription("Update download "+list.optString("name"));footer.addView(update,new LayoutParams(-1,-2));}}
        else if(partial==null){TextView where=label("On server · streams on your home network");where.setTextSize(13);where.setTextColor(colors.muted);footer.addView(where);Button download=action("↓ Download offline",()->startDownload(list));download.setTextColor(colors.accent);download.setContentDescription("Download offline "+list.optString("name"));footer.addView(download,new LayoutParams(-1,-2));TextView hint=label("Download to play it anywhere, away from home too");hint.setTextSize(13);hint.setTextColor(colors.muted);footer.addView(hint);}
        if(partial!=null){TextView progress=label(partial.optInt("count")+" of "+partial.optInt("total")+" songs saved · download paused");progress.setTextSize(14);footer.addView(progress);LinearLayout actions=new LinearLayout(activity);Button resume=action("Resume download",()->startDownload(list));resume.setTextColor(colors.accent);resume.setContentDescription("Resume download "+list.optString("name"));actions.addView(resume,new LayoutParams(0,-2,1));Button discard=action("Discard",()->new AlertDialog.Builder(activity).setTitle("Discard interrupted download?").setMessage("Only this unfinished download is removed. The server music and any completed offline copy are kept.").setPositiveButton("Discard",(d,n)->{try{LibraryOffline.discardPartial(activity,list);}catch(Exception e){error(e);}}).setNegativeButton("Keep",null).show());discard.setContentDescription("Discard interrupted download "+list.optString("name"));actions.addView(discard);footer.addView(actions);}
        if(job!=null&&!job.error.isEmpty()){TextView failed=label(job.error);failed.setTextSize(13);failed.setTextColor(colors.muted);footer.addView(failed);}
    }
    private void startDownload(JSONObject list){try{LibraryOffline.start(activity,list);}catch(Exception e){error(e);}}
    private void cancelDownload(JSONObject list){try{LibraryOffline.cancel(list);}catch(Exception e){error(e);}}
    private void manageOffline(JSONObject list){new AlertDialog.Builder(activity).setTitle(list.optString("name")+" · Offline copy").setItems(new String[]{"Play offline in Player","Play offline in DJ","Update downloaded songs","Remove download from phone"},(d,n)->{try{if(n==0)play(list,0,true);if(n==1)play(list,1,true);if(n==2)LibraryOffline.start(activity,list);if(n==3)new AlertDialog.Builder(activity).setTitle("Remove downloaded copy?").setMessage("The server playlist and original music stay in place.").setPositiveButton("Remove download",(x,y)->{try{LibraryOffline.remove(activity,list);}catch(Exception e){error(e);}}).setNegativeButton("Keep",null).show();}catch(Exception e){error(e);}}).setNegativeButton("Close",null).show();}
    private void createPrimary(boolean smart){try{if(!smart&&PlaylistSync.enabled(activity))PlaylistSyncUi.create(activity,false);else create(smart);}catch(Exception error){error(error);}}
    private void create(boolean smart){
        PlaylistSyncUi.newPlaylist(activity,smart,(name,visibility)->{
            JSONObject list=new JSONObject().put("id",UUID.randomUUID().toString()).put("name",name)
                .put("smart",smart).put("songs",new JSONArray()).put("source","").put("visibility",visibility);
            if (smart) {
                ContentPolicy.apply(list, ContentPolicy.AVOID_EXPLICIT);
                list.put("_initial_curation", true);
            }
            PhonePlaylists.save(activity,list);
            PlaylistSync.wake(activity);
            draw();
            edit(list);
        });
    }
    private void menu(JSONObject list){
        boolean server=list.has("_sync_envelope"),draft=list.has("_phone_local_draft");
        boolean readOnly=PlaylistSync.ownedByAnotherDevice(activity,list);
        List<String> labels=new ArrayList<>(Arrays.asList("Preview","Play in Player","Play in DJ"));
        final int editChoice=readOnly?-1:labels.size();if(editChoice>=0)labels.add("Edit");
        final int pendingEdit=server&&draft&&!readOnly?labels.size():-1;if(pendingEdit>=0)labels.add("Edit my unsent changes");
        final int publishChoice=server?-1:labels.size();if(publishChoice>=0)labels.add("Publish a separate server copy…");
        final int localDelete=server?-1:labels.size();if(localDelete>=0)labels.add("Delete…");
        boolean saved=false;try{saved=server&&LibraryOffline.saved(activity,list)!=null;}catch(Exception error){error(error);}
        final int offlineChoice=saved?labels.size():-1;if(saved)labels.add("Play downloaded copy");final int offlineDjChoice=saved?labels.size():-1;if(saved)labels.add("Play downloaded copy in DJ");final int phoneChoice=draft?labels.size():-1;if(draft)labels.add("Play my unsent changes");
        JSONObject envelope=server?list.optJSONObject("_sync_envelope"):null;
        final int deleteChoice=server&&!readOnly?labels.size():-1;if(deleteChoice>=0)labels.add("Delete…");
        final int copyChoice=readOnly?labels.size():-1;if(copyChoice>=0)labels.add("Copy to my playlists");
        boolean canChangeVisibility=false;
        if(server)try{canChangeVisibility=PlaylistSync.canChangeVisibility(activity,list);}catch(Exception ignored){/* Saved cards remain playable offline. */}
        final int visibilityChoice=canChangeVisibility?labels.size():-1;
        if(visibilityChoice>=0)labels.add("Visibility…");
        final int linkChoice=canChangeVisibility&&envelope!=null&&"private".equals(envelope.optString("visibility"))&&PlaylistSync.supportsSharing(activity)?labels.size():-1;
        if(linkChoice>=0)labels.add("Copy private link…");
        new AlertDialog.Builder(activity).setTitle(list.optString("name")).setItems(labels.toArray(new String[0]),(d,n)->{
            if(n==visibilityChoice){PlaylistSyncUi.changeVisibility(activity,list);return;}
            if(n==linkChoice){PlaylistSharingUi.copyLink(activity,list);return;}
            if(n==copyChoice){PlaylistSyncUi.copyToMyPlaylists(activity,list,this::draw);return;}if(n==deleteChoice){new AlertDialog.Builder(activity).setTitle("Delete from server?").setMessage("Delete \u201c"+list.optString("name")+"\u201d from the server? It will be removed from every device. Songs stay in the library.").setPositiveButton("Delete",(a,b)->{try{PlaylistSync.deleteFromServer(activity,list);draw();}catch(Exception error){error(error);}}).setNegativeButton("Cancel",null).show();return;}if(n==offlineChoice){play(list,0,true);return;}if(n==offlineDjChoice){play(list,1,true);return;}if(n==phoneChoice){try{play(PlaylistSyncModel.copy(list.getJSONObject("_phone_local_draft")));}catch(Exception error){error(error);}return;}
            if(n==0)play(list,2);else if(n==1)play(list,0,false,server);else if(n==2)play(list,1,false,server);else if(n==editChoice)edit(list);
            else if(n==pendingEdit)try{edit(PlaylistSyncModel.copy(list.getJSONObject("_phone_local_draft")));}catch(Exception error){error(error);}
            else if(n==publishChoice)PlaylistSyncUi.publishLocal(activity,list);
            else if(n==localDelete)new AlertDialog.Builder(activity).setTitle("Delete playlist?").setMessage("Songs and original files are retained.").setPositiveButton("Delete",(a,b)->{try{PhonePlaylists.remove(activity,list.getString("id"));draw();}catch(Exception error){error(error);}}).setNegativeButton("Cancel",null).show();
        }).setNegativeButton("Close",null).show();
    }

    private void play(JSONObject list){play(list,0);}
    private void playBound(JSONObject list,List<MediaItem> items){try{host.play(PlaylistPlaybackSource.bind(activity,items,list));}catch(Exception error){error(error);}}
    private void deliver(JSONObject list,List<MediaItem> items,int destination){if(destination==2){PlaylistPreview.show(activity,items,()->playBound(list,items),()->host.dj(items,list));}else if(destination==1)host.dj(items,list);else playBound(list,items);}
    private void play(JSONObject list,int destination){play(list,destination,false);}
    private void play(JSONObject list,int destination,boolean useOffline){play(list,destination,useOffline,false);}
    private void play(JSONObject list,int destination,boolean useOffline,boolean streamOnly){
        if(activity.isFinishing()||!isAttachedToWindow())return;
        final long request=playEpoch.incrementAndGet();
        Toast.makeText(activity,"Preparing playlist…",Toast.LENGTH_SHORT).show();
        if(playbackWorker==null||playbackWorker.isShutdown())playbackWorker=java.util.concurrent.Executors.newSingleThreadExecutor();
        playbackWorker.execute(()->{
            if(request!=playEpoch.get())return;
            try{
                // Choose the completed download before any network request. Explicit Stream stays remote.
                JSONObject savedCopy=list.has("_sync_envelope")?LibraryOffline.saved(activity,list):null;
                if(useOffline||(!streamOnly&&savedCopy!=null&&!savedCopy.optBoolean("selected_songs_only"))){
                    if(savedCopy==null)throw new IllegalStateException("This playlist has no downloaded copy yet.");
                    playOffline(list,destination,request,null);return;
                }
                if(list.has("_sync_envelope")&&PlaylistSync.hasBinding(activity)){
                    PlaylistSync.StreamedPlaylist prepared;
                    try{prepared=PlaylistSync.stream(activity,list,()->request==playEpoch.get());}
                    catch(Exception failure){
                        // Away from home: use the download if there is one, otherwise say so plainly.
                        if(!PlainError.unreachable(failure))throw failure;
                        if(LibraryOffline.saved(activity,list)==null)throw new IllegalStateException(PlainError.AWAY);
                        playOffline(list,destination,request,"Server not reachable · playing your downloaded copy");return;
                    }
                    activity.runOnUiThread(()->{
                        if(activity.isFinishing()||request!=playEpoch.get()){PrivateLibraryPlayback.discard(prepared.token);return;}
                        try{PlaylistSync.playStream(activity,prepared,()->deliver(list,prepared.items,destination));}
                        catch(Exception failure){PrivateLibraryPlayback.discard(prepared.token);error(failure);}
                    });
                    return;
                }
                if(list.has("_sync_envelope")){if(LibraryOffline.saved(activity,list)!=null){playOffline(list,destination,request,"Server not connected · playing your downloaded copy");return;}throw new IllegalStateException(PlainError.AWAY);}
                List<MediaItem> songs=PhonePlaylists.tracks(activity,list);
                activity.runOnUiThread(()->{if(!activity.isFinishing()&&request==playEpoch.get())try{
                    int saved=list.optJSONArray("songs")==null?0:list.optJSONArray("songs").length();
                    if(songs.isEmpty()||!list.optBoolean("smart")&&songs.size()<saved){
                        String note=list.optBoolean("smart")?"No songs on this phone match these rules. Edit the music sources or filters.":saved+" songs are saved in this playlist, but "+songs.size()+" are linked to music on this phone. Add the missing music or edit this playlist. To use server music, open its server playlist and stream it or download it offline.";
                        AlertDialog.Builder missing=new AlertDialog.Builder(activity).setTitle("Playlist music unavailable").setMessage(note).setNegativeButton("Close",null).setNeutralButton("Edit playlist",(d,n)->edit(list));
                        if(songs.isEmpty())missing.setPositiveButton("Add music",(d,n)->{android.view.View add=activity.getWindow().getDecorView().findViewWithTag("library-add-music-toolbar");if(add!=null)add.performClick();});
                        else missing.setPositiveButton("Play "+songs.size()+" available",(d,n)->{try{LibraryOffline.requireCurrent(activity,songs);deliver(list,songs,destination);}catch(Exception error){error(error);}});
                        missing.show();return;
                    }
                    LibraryOffline.requireCurrent(activity,songs);deliver(list,songs,destination);
                }catch(Exception error){error(error);}});
            }catch(Exception failure){activity.runOnUiThread(()->{if(!activity.isFinishing()&&request==playEpoch.get())error(failure);});}
        });
    }
    /** Runs on the playback worker; hands the downloaded songs to the Player or DJ. */
    private void playOffline(JSONObject list,int destination,long request,String note)throws Exception{
        List<MediaItem> offline=LibraryOffline.items(activity,list);
        activity.runOnUiThread(()->{if(!activity.isFinishing()&&request==playEpoch.get())try{LibraryOffline.requireCurrent(activity,offline);if(note!=null)Toast.makeText(activity,note,Toast.LENGTH_SHORT).show();deliver(list,offline,destination);}catch(Exception error){error(error);}});
    }
    private void edit(JSONObject listToEdit) {
        JSONObject local = listToEdit.optJSONObject("_phone_local_draft");
        JSONObject original = local != null && local.optBoolean("smart") ? local : listToEdit;
        if (original.has("_sync_envelope")) {
            PlaylistSyncUi.edit(activity, original, () -> play(original));
            return;
        }
        try {
        JSONObject list=new JSONObject(original.toString());LinearLayout body=new LinearLayout(activity);body.setOrientation(VERTICAL);body.addView(label("Phone-only draft. Save changes before publishing a reviewed server copy."));body.addView(action("Publish saved version to server…",()->PlaylistSyncUi.publishLocal(activity,original)));body.setBackgroundColor(colors.surface);body.setPadding(18,12,18,18);ScrollView scroll=new ScrollView(activity);scroll.addView(body);EditText name=new EditText(activity);name.setTextColor(colors.text);name.setHintTextColor(colors.muted);name.setText(list.optString("name"));body.addView(name);
        if(list.optBoolean("smart")){
            body.addView(label("Music sources"));TextView source=label(sourceSummary(list));body.addView(source);
            TextView membership = label(membershipLabel(list));
            body.addView(membership);
            body.addView(action("Review song list update", () -> reviewMembership(list, membership)));
            body.addView(action("Choose music sources",()->sources(list,source)));
            body.addView(action("Choose individual songs",()->selectSongs(list,()->{try{JSONArray selected=list.optJSONArray("sources");if(selected==null){selected=new JSONArray();if(!list.optString("source").isEmpty())selected.put(list.optString("source"));}if(!PhoneSmartRules.contains(selected,"selection"))selected.put("selection");list.put("sources",selected).put("source",selected.optString(0));source.setText(sourceSummary(list));}catch(Exception e){error(e);}})));
            body.addView(label("Mixing style"));RadioGroup style=new RadioGroup(activity);style.setOrientation(HORIZONTAL);String[] styles={"Hype","Steady","Chill"};for(int i=0;i<styles.length;i++){RadioButton option=new RadioButton(activity);option.setId(android.view.View.generateViewId());option.setText(styles[i]);option.setTextColor(colors.text);style.addView(option);if(styles[i].equalsIgnoreCase(list.optString("style","Steady")))style.check(option.getId());}body.addView(style);
            Switch manual=new Switch(activity);Chrome.toggle(manual,colors);manual.setText(list.optDouble("energy",-1)>=0?"Energy: Manual":"Energy: Auto");manual.setTextColor(colors.text);manual.setChecked(list.optDouble("energy",-1)>=0);body.addView(manual);SeekBar energy=new SeekBar(activity);Chrome.slider(energy,colors.accent);energy.setMax(100);energy.setProgress((int)((list.optDouble("energy",-1)<0?.5:list.optDouble("energy",.5))*100));body.addView(energy);energy.setVisibility(manual.isChecked()?VISIBLE:GONE);manual.setOnCheckedChangeListener((v,on)->{manual.setText(on?"Energy: Manual":"Energy: Auto");energy.setVisibility(on?VISIBLE:GONE);});

            body.addView(action("Preview suggested order",()->{try{list.put("style",styles[styleIndex(style)]).put("energy",manual.isChecked()?energy.getProgress()/100.:-1);preview(list);}catch(Exception error){error(error);}}));
            body.addView(action("Genres & filters",()->new PhoneSmartEditor(activity,colors,list).show()));
            body.setTag(new Object[]{style,manual,energy});
        }else{
            body.addView(action("Choose songs",()->selectSongs(list,()->{})));body.addView(action("Edit song order",()->order(list)));
        }
        AlertDialog dialog=new AlertDialog.Builder(activity).setTitle("Edit playlist").setView(scroll).setPositiveButton("Save Playlist",null).setNeutralButton("Play",null).setNegativeButton("Cancel",null).create();dialog.setOnShowListener(v->{dialog.getButton(-1).setOnClickListener(b->{try{String value=name.getText().toString().trim();if(value.isEmpty())throw new IllegalArgumentException("Enter a playlist name");list.put("name",value);if(list.optBoolean("smart")){Object[] fields=(Object[])body.getTag();list.put("style",new String[]{"Hype","Steady","Chill"}[styleIndex((RadioGroup)fields[0])]).put("energy",((Switch)fields[1]).isChecked()?((SeekBar)fields[2]).getProgress()/100.:-1);if(list.optString("source").isEmpty()&&(list.optJSONArray("sources")==null||list.optJSONArray("sources").length()==0))throw new IllegalArgumentException("Choose a music source first");}saveEditedPlaylist(list, dialog);}catch(Exception error){error(error);}});dialog.getButton(-3).setOnClickListener(b->{try{if(list.optBoolean("smart")){Object[] fields=(Object[])body.getTag();list.put("style",new String[]{"Hype","Steady","Chill"}[styleIndex((RadioGroup)fields[0])]).put("energy",((Switch)fields[1]).isChecked()?((SeekBar)fields[2]).getProgress()/100.:-1);}play(list);}catch(Exception error){error(error);}});});dialog.show();
    }catch(Exception error){error(error);}}
    private static String membershipLabel(JSONObject list) {
        JSONArray saved = list.optJSONArray("curated_tracks");
        return saved == null ? "No saved song list yet" : saved.length() + " songs in the saved list";
    }

    private void reviewMembership(JSONObject list, TextView summary) {
        try {
            JSONObject current = new JSONObject(list.toString());
            java.util.concurrent.ExecutorService worker = java.util.concurrent.Executors.newSingleThreadExecutor();
            worker.execute(() -> {
                try {
                    JSONArray proposed = PhonePlaylists.proposeMembership(activity, current);
                    java.util.Set<String> before = membershipIds(current.optJSONArray("curated_tracks"));
                    java.util.Set<String> after = membershipIds(proposed);
                    java.util.Set<String> added = new java.util.LinkedHashSet<>(after);
                    java.util.Set<String> removed = new java.util.LinkedHashSet<>(before);
                    added.removeAll(before);
                    removed.removeAll(after);
                    StringBuilder changes = new StringBuilder();
                    for (MediaItem song : LibraryStore.read(activity)) {
                        String change = added.contains(song.mediaId) ? "Add" : removed.contains(song.mediaId) ? "Remove" : null;
                        if (change != null) changes.append(change).append(" · ").append(song.mediaMetadata.title).append('\n');
                    }
                    activity.runOnUiThread(() -> {
                        if (activity.isFinishing()) return;
                        new AlertDialog.Builder(activity)
                            .setTitle(added.size() + " to add · " + removed.size() + " to remove")
                            .setMessage(changes.length() == 0 ? "No song list changes." : changes.toString())
                            .setPositiveButton("Apply", (dialog, which) -> {
                                try {
                                    list.put("curated_tracks", proposed);
                                    list.remove("_initial_curation");
                                    summary.setText(membershipLabel(list));
                                } catch (JSONException failure) { error(failure); }
                            })
                            .setNegativeButton("Cancel", null).show();
                    });
                } catch (Exception failure) {
                    activity.runOnUiThread(() -> error(failure));
                } finally {
                    worker.shutdown();
                }
            });
        } catch (JSONException failure) { error(failure); }
    }

    private static java.util.Set<String> membershipIds(JSONArray songs) {
        java.util.Set<String> ids = new java.util.LinkedHashSet<>();
        if (songs != null) for (int i = 0; i < songs.length(); i++) ids.add(songs.optString(i));
        return ids;
    }

    private void saveEditedPlaylist(JSONObject list, AlertDialog dialog) throws JSONException {
        Button save = dialog.getButton(AlertDialog.BUTTON_POSITIVE);
        if (!list.optBoolean("_initial_curation")) {
            PhonePlaylists.save(activity, list);
            finishPlaylistSave(dialog);
            return;
        }
        JSONObject current = new JSONObject(list.toString());
        save.setEnabled(false);
        java.util.concurrent.ExecutorService worker = java.util.concurrent.Executors.newSingleThreadExecutor();
        worker.execute(() -> {
            try {
                current.put("curated_tracks", PhonePlaylists.proposeMembership(activity, current));
                current.remove("_initial_curation");
                activity.runOnUiThread(() -> {
                    if (!dialog.isShowing() || activity.isFinishing()) return;
                    try {
                        PhonePlaylists.save(activity, current);
                        finishPlaylistSave(dialog);
                    } catch (Exception failure) {
                        save.setEnabled(true);
                        error(failure);
                    }
                });
            } catch (Exception failure) {
                activity.runOnUiThread(() -> {
                    save.setEnabled(true);
                    error(failure);
                });
            } finally {
                worker.shutdown();
            }
        });
    }

    private void finishPlaylistSave(AlertDialog dialog) {
        PlaylistSync.wake(activity);
        dialog.dismiss();
        draw();
        Toast.makeText(activity, "Playlist saved", Toast.LENGTH_SHORT).show();
    }

    private void preview(JSONObject draft){try{JSONObject snapshot=new JSONObject(draft.toString());Toast.makeText(activity,"Preparing preview…",Toast.LENGTH_SHORT).show();java.util.concurrent.ExecutorService worker=java.util.concurrent.Executors.newSingleThreadExecutor();worker.execute(()->{try{List<MediaItem> ordered=PhonePlaylists.tracks(activity,snapshot);StringBuilder text=new StringBuilder();for(int i=0;i<Math.min(100,ordered.size());i++)text.append(i+1).append(". ").append(ordered.get(i).mediaMetadata.title).append('\n');activity.runOnUiThread(()->{if(!activity.isFinishing())new AlertDialog.Builder(activity).setTitle("Mix order · "+ordered.size()+" songs").setMessage(text.length()==0?"No songs match. Check sources, downloaded music and filters.":text.toString()).setPositiveButton("Done",null).show();});}catch(Exception e){activity.runOnUiThread(()->error(e));}finally{worker.shutdown();}});}catch(Exception e){error(e);}}
    private static int styleIndex(RadioGroup group){return Math.max(0,group.indexOfChild(group.findViewById(group.getCheckedRadioButtonId())));}
    private String sourceSummary(JSONObject list){JSONArray sources=list.optJSONArray("sources");if(sources==null)return sourceName(list.optString("source"));if(sources.length()==0)return "Choose folders or playlists";StringBuilder text=new StringBuilder();for(int i=0;i<sources.length();i++){if(i>0)text.append("\n");text.append(sourceName(sources.optString(i)));}return text.toString();}
    private String sourceName(String source){if(source.equals("all"))return "All phone music";if(source.equals("selection"))return "Selected individual songs";if(source.startsWith("folder:"))return source.substring(7);try{JSONArray lists=PhonePlaylists.read(activity);for(int i=0;i<lists.length();i++)if(source.equals(lists.getJSONObject(i).optString("id")))return lists.getJSONObject(i).optString("name");}catch(Exception ignored){}return "Choose a folder or playlist";}
    private void sources(JSONObject list,TextView label){try{List<String> names=new ArrayList<>(),ids=new ArrayList<>();names.add("All phone music");ids.add("all");names.add("Selected individual songs");ids.add("selection");Set<String> folders=new TreeSet<>();for(Object value:activity.getSharedPreferences("phone-folders",0).getAll().values())if(value instanceof String)folders.add((String)value);for(String folder:folders){names.add("Folder · "+folder);ids.add("folder:"+folder);}JSONArray lists=PhonePlaylists.read(activity);for(int i=0;i<lists.length();i++){JSONObject other=lists.getJSONObject(i);if(!other.optBoolean("smart")){names.add("Playlist · "+other.optString("name"));ids.add(other.getString("id"));}}JSONArray selected=list.optJSONArray("sources");if(selected!=null)for(int i=0;i<selected.length();i++)if(!ids.contains(selected.optString(i))){ids.add(selected.optString(i));names.add("Unavailable source · "+sourceName(selected.optString(i)));}boolean[] checked=new boolean[ids.size()];for(int i=0;i<ids.size();i++)checked[i]=selected==null?ids.get(i).equals(list.optString("source")):PhoneSmartRules.contains(selected,ids.get(i));new AlertDialog.Builder(activity).setTitle("Music sources · includes subfolders").setMultiChoiceItems(names.toArray(new String[0]),checked,(d,n,value)->checked[n]=value).setPositiveButton("Use sources",(d,n)->{try{JSONArray next=new JSONArray();for(int i=0;i<ids.size();i++)if(checked[i])next.put(ids.get(i));list.put("sources",next).put("source",next.length()>0?next.getString(0):"");label.setText(sourceSummary(list));}catch(Exception error){error(error);}}).setNegativeButton("Cancel",null).show();}catch(Exception error){error(error);}}
    private void selectSongs(JSONObject list,Runnable done){try{List<MediaItem> library=LibraryStore.read(activity);String[] titles=new String[library.size()];boolean[] checked=new boolean[library.size()];Set<String> selected=new HashSet<>();JSONArray old=list.optJSONArray("songs");if(old!=null)for(int i=0;i<old.length();i++)selected.add(old.getString(i));for(int i=0;i<library.size();i++){titles[i]=String.valueOf(library.get(i).mediaMetadata.title);checked[i]=selected.contains(library.get(i).mediaId);}new AlertDialog.Builder(activity).setTitle("Playlist songs").setMultiChoiceItems(titles,checked,(d,n,value)->checked[n]=value).setPositiveButton("Use songs",(d,n)->{try{JSONArray songs=new JSONArray();Set<String> added=new HashSet<>();if(old!=null)for(int i=0;i<old.length();i++)for(int j=0;j<library.size();j++)if(checked[j]&&old.getString(i).equals(library.get(j).mediaId)){songs.put(old.getString(i));added.add(old.getString(i));}for(int i=0;i<library.size();i++)if(checked[i]&&added.add(library.get(i).mediaId))songs.put(library.get(i).mediaId);list.put("songs",songs);done.run();}catch(Exception error){error(error);}}).setNegativeButton("Cancel",null).show();}catch(Exception error){error(error);}}
    private void order(JSONObject list){try{List<MediaItem> tracks=PhonePlaylists.tracks(activity,list);String[] titles=new String[tracks.size()];for(int i=0;i<tracks.size();i++)titles[i]=(i+1)+". "+tracks.get(i).mediaMetadata.title;new AlertDialog.Builder(activity).setTitle("Choose a song to move").setItems(titles,(d,n)->new AlertDialog.Builder(activity).setItems(new String[]{"Move up","Move down","Remove"},(a,op)->{try{List<MediaItem> next=new ArrayList<>(tracks);if(op==0&&n>0)Collections.swap(next,n,n-1);if(op==1&&n+1<next.size())Collections.swap(next,n,n+1);if(op==2)next.remove(n);JSONArray ids=new JSONArray();for(MediaItem song:next)ids.put(song.mediaId);list.put("songs",ids);order(list);}catch(Exception error){error(error);}}).show()).setNegativeButton("Done",null).show();}catch(Exception error){error(error);}}
    static void trackDetails(Activity activity,MediaItem item){Appearance palette=new Appearance(activity);LinearLayout form=new LinearLayout(activity);form.setOrientation(VERTICAL);form.setBackgroundColor(palette.surface);EditText bpm=new EditText(activity),key=new EditText(activity);bpm.setTextColor(palette.text);bpm.setHintTextColor(palette.muted);key.setTextColor(palette.text);key.setHintTextColor(palette.muted);bpm.setInputType(8194);bpm.setHint("BPM (blank if unknown)");double current=PhonePlaylists.bpm(activity,item);bpm.setText(current>0?String.valueOf(current):"");key.setHint("Key / Camelot (optional)");SharedPreferences prefs=activity.getSharedPreferences("phone-track-details",0);key.setText(prefs.getString(item.mediaId+":key",""));form.addView(bpm);form.addView(key);RatingBar rating=new RatingBar(activity,null,android.R.attr.ratingBarStyleSmall);rating.setIsIndicator(false);rating.setNumStars(5);rating.setStepSize(1);rating.setRating(prefs.getInt(item.mediaId+":rating",0));form.addView(rating);TextView label=new TextView(activity);label.setTextColor(palette.text);label.setText("Energy · 0–100% (local override)");form.addView(label);SeekBar energy=new SeekBar(activity);energy.setMax(100);energy.setProgress((int)(PhonePlaylists.energy(activity,item)*100));form.addView(energy);AlertDialog dialog=new AlertDialog.Builder(activity).setTitle(String.valueOf(item.mediaMetadata.title)).setView(form).setPositiveButton("Save",null).setNegativeButton("Cancel",null).create();dialog.setOnShowListener(v->dialog.getButton(-1).setOnClickListener(b->{try{String value=bpm.getText().toString().trim();float tempo=value.isEmpty()?0:Float.parseFloat(value);if(!Float.isFinite(tempo)||tempo<0||tempo>400)throw new IllegalArgumentException("BPM must be between 0 and 400");prefs.edit().putFloat(item.mediaId+":bpm",tempo).putString(item.mediaId+":key",key.getText().toString().trim()).putFloat(item.mediaId+":energy",energy.getProgress()/100f).putInt(item.mediaId+":rating",(int)rating.getRating()).apply();dialog.dismiss();}catch(Exception error){Toast.makeText(activity,error.getMessage(),Toast.LENGTH_LONG).show();}}));dialog.show();}
}
