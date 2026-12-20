package cloud.gitwide.ampverse;

import android.content.Context;
import android.os.*;
import android.util.AtomicFile;
import androidx.media3.common.*;
import org.json.*;
import java.io.*;
import java.nio.file.*;
import java.util.*;
import java.util.concurrent.*;
import java.util.concurrent.atomic.AtomicBoolean;

/** Playlist audio downloads. Only previously downloaded playlists can refresh automatically. */
@androidx.annotation.OptIn(markerClass=androidx.media3.common.util.UnstableApi.class)
final class LibraryOffline {
    static final class Job {
        final AtomicBoolean cancel=new AtomicBoolean();
        volatile boolean done;volatile int completed,total;volatile String message="Preparing download…",error="";
        volatile okhttp3.Call call;
        android.net.Network wifi;
        volatile boolean interrupted;
    }
    private static final Map<String,Job> JOBS=new ConcurrentHashMap<>();
    private static final Set<Runnable> LISTENERS=new CopyOnWriteArraySet<>();
    private static final ExecutorService WORK=Executors.newSingleThreadExecutor();
    private static final Handler MAIN=new Handler(Looper.getMainLooper());
    private static boolean stagesCleaned;private static final java.util.concurrent.atomic.AtomicLong REVISION=new java.util.concurrent.atomic.AtomicLong();
    static long revision(){return REVISION.get();}
    /** One finite cleanup pass per actual sync event. No discovery, downloads, or retry timer. */
    static void synchronize(Context context,String binding,JSONObject state){
        Context c=context.getApplicationContext();WORK.execute(()->{
            try{
                JSONObject documents=state.getJSONObject("documents");Iterator<String> ids=documents.keys();
                while(ids.hasNext()){
                    String id=ids.next();JSONObject entry=documents.getJSONObject(id),confirmed=entry.optJSONObject("baseline");
                    if(confirmed==null)continue;String key=PlaylistSync.hash(binding+"\n"+id);JSONObject record=read(index(c,key));if(record==null)continue;
                    File dir=folder(c,record);if(!dir.isDirectory())continue;
                    File catalog=new File(dir,"ampdj/catalog.ampdb");String previousDocument=CatalogStore.get(catalog,"offline-playlist");
                    JSONObject album=previousDocument==null?RadioOffline.album(dir):new JSONObject(previousDocument),source=album.getJSONObject("source");
                    if(!state.getString("server_id").equals(source.optString("server_id"))||!state.getString("library_id").equals(source.optString("library_id"))||!id.equals(album.getJSONObject("playlist").optString("id")))throw new IOException("Offline playlist identity changed; files retained");
                    JSONObject next=OfflinePlaylistPrune.plan(album,confirmed);JSONArray pending=next.getJSONArray("pending_removals");if(pending.length()==0)continue;
                    Map<String,File> files=new LinkedHashMap<>();Set<String> uris=new HashSet<>();
                    for(int n=0;n<pending.length();n++){
                        JSONObject item=pending.getJSONObject(n);String name=item.getString("file");
                        if(item.has("uri")||!name.matches("track-[0-9a-f]{64}\\.[A-Za-z0-9]{1,8}"))throw new IOException("Invalid downloaded song path; files retained");
                        File audio=new File(dir,name);if(Files.isSymbolicLink(audio.toPath())||!audio.getCanonicalFile().getParentFile().equals(dir.getCanonicalFile()))throw new IOException("Downloaded song left app storage; files retained");
                        files.put(name,audio);uris.add(android.net.Uri.fromFile(audio).toString());
                    }
                    String plannedDocument=next.toString();
                    synchronized(INDEX){JSONObject current=read(index(c,key));if(current==null||!current.getString("folder").equals(record.getString("folder")))continue;if(!CatalogStore.putIfUnchanged(catalog,"offline-playlist",previousDocument,plannedDocument))throw new IOException("Offline markings or cues changed during cleanup; newer edits and audio were kept");}
                    Set<String> busy=onMain(()->{
                        Set<String> retained=new HashSet<>();Player player=PlaybackService.player();
                        if(player!=null)for(int n=player.getMediaItemCount()-1;n>=0;n--){MediaItem item=player.getMediaItemAt(n);String uri=item.localConfiguration==null?"":item.localConfiguration.uri.toString();if(!uris.contains(uri))continue;if(n==player.getCurrentMediaItemIndex()&&player.getPlayWhenReady()&&player.getPlaybackState()!=Player.STATE_ENDED)retained.add(uri);else player.removeMediaItem(n);}
                        DjEngine dj=PlaybackService.existingDj();if(dj!=null)retained.addAll(dj.retireOfflineFiles(uris));return retained;
                    });
                    JSONArray remaining=new JSONArray();
                    for(int n=0;n<pending.length();n++){JSONObject item=pending.getJSONObject(n);File audio=files.get(item.getString("file"));if(busy.contains(android.net.Uri.fromFile(audio).toString())||audio.exists()&&!audio.delete())remaining.put(item);}
                    next.put("pending_removals",remaining);JSONArray kept=next.getJSONArray("items");long bytes=0;int analyzed=0;Set<String> counted=new HashSet<>();
                    for(int n=0;n<kept.length();n++){JSONObject item=kept.getJSONObject(n);if(counted.add(item.getString("file")))bytes+=item.getLong("bytes");if(item.optBoolean("analysis_available"))analyzed++;}
                    // Removing files cannot confirm that additions in the same edit were downloaded.
                    record.put("count", kept.length()).put("bytes", bytes)
                            .put("analysis_count", analyzed);
                    OfflineChangeCounts.afterCleanup(record, pending, trackKeys(kept));
                    synchronized(INDEX){JSONObject current=read(index(c,key));if(current==null||!current.getString("folder").equals(record.getString("folder")))continue;write(index(c,key),record);/* Keep the durable pending list until the summary is committed. */if(!CatalogStore.putIfUnchanged(catalog,"offline-playlist",plannedDocument,next.toString()))throw new IOException("Offline markings or cues changed during cleanup; newer edits and pending cleanup were kept");}
                    REVISION.incrementAndGet();changed(key);
                }
            }catch(Exception error){android.util.Log.w("AMPOffline","Downloaded song cleanup retained its pending work",error);}
        });
    }
    static boolean wifiUpdates(Context c) {
        return c.getSharedPreferences("library-offline-selection", 0).getBoolean("wifi-updates", false);
    }

    static void setWifiUpdates(Context c, boolean enabled) {
        c.getSharedPreferences("library-offline-selection", 0).edit().putBoolean("wifi-updates", enabled).apply();
        if (enabled) PlaylistSync.refreshIfConnected(c);
        else stopAutomaticUpdates();
    }

    static android.net.Network wifi(Context c) {
        android.net.ConnectivityManager manager = c.getSystemService(android.net.ConnectivityManager.class);
        android.net.Network network = manager == null ? null : manager.getActiveNetwork();
        if (network == null) return null;
        android.net.NetworkCapabilities caps = manager.getNetworkCapabilities(network);
        return caps != null && caps.hasTransport(android.net.NetworkCapabilities.TRANSPORT_WIFI)
                && !caps.hasTransport(android.net.NetworkCapabilities.TRANSPORT_CELLULAR)
                && caps.hasCapability(android.net.NetworkCapabilities.NET_CAPABILITY_NOT_METERED) ? network : null;
    }

    static void stopAutomaticUpdates() {
        for (Job job : JOBS.values()) {
            if (job.wifi == null || job.done) continue;
            job.interrupted = true;
            job.cancel.set(true);
            okhttp3.Call call = job.call;
            if (call != null) call.cancel();
        }
    }

    // Called after an accepted sync, on the same serial worker as cleanup and manual transfers.
    static void refreshDownloads(Context c, String binding) {
        if (!wifiUpdates(c)) return;
        WORK.execute(() -> {
            android.net.Network network = wifi(c);
            if (network == null || !wifiUpdates(c) || !PlaylistSync.connectedTo(binding)) return;
            JSONArray lists = PlaylistSync.lists(c, binding);
            for (int n = 0; n < lists.length(); n++) {
                if (!wifiUpdates(c) || !network.equals(wifi(c)) || !PlaylistSync.connectedTo(binding)) return;
                try {
                    JSONObject list = lists.getJSONObject(n);
                    String key = key(list);
                    JSONObject saved = saved(c, list);
                    if (saved == null || partial(c, list) != null || read(pending(c, key)) != null) continue;
                    Set<String> choice = skippedSongs(c, list);
                    if (!OfflineFreshness.needsRefresh(list, saved, choice)) continue;
                    JSONObject album = RadioOffline.album(folder(c, saved));
                    JSONArray conflicts = album.optJSONArray("conflicts");
                    if (conflicts != null && conflicts.length() > 0) continue;
                    Job job = onMain(() -> {
                        Job previous = JOBS.get(key);
                        if (previous != null && !previous.interrupted && (previous.cancel.get() || !previous.error.isEmpty())) return null;
                        if (!wifiUpdates(c) || !network.equals(wifi(c)) || !PlaylistSync.connectedTo(binding)
                                || !choice.equals(skippedSongs(c, list)) || !stillSaved(c, list, saved)) return null;
                        return begin(c, list, key, choice, false, network);
                    });
                    if (job != null) {
                        download(c, list, key, job, choice);
                        if (job.cancel.get()) return;
                    }
                } catch (Exception unavailable) {
                    // A busy playlist, insufficient space or a missing drive must not block another playlist.
                    android.util.Log.i("AMPOffline", "Automatic update deferred. The saved copy was kept.");
                }
            }
        });
    }

    private static boolean stillSaved(Context c, JSONObject list, JSONObject before) throws Exception {
        JSONObject current = saved(c, list);
        return current != null && before.getString("folder").equals(current.optString("folder"));
    }

    static void listen(Runnable r){LISTENERS.add(r);}static void unlisten(Runnable r){LISTENERS.remove(r);}
    private static final Set<String> DIRTY=new HashSet<>();private static boolean posted;private static volatile Set<String> changedKeys=Collections.emptySet();
    static Set<String> changedKeys(){return changedKeys;}
    private static void changed(String key){synchronized(DIRTY){DIRTY.add(key);if(posted)return;posted=true;}MAIN.postDelayed(()->{synchronized(DIRTY){changedKeys=Collections.unmodifiableSet(new HashSet<>(DIRTY));DIRTY.clear();posted=false;}for(Runnable r:LISTENERS)r.run();},100);}
    static String key(JSONObject list)throws Exception{return PlaylistSync.hash(list.getString("_sync_binding")+"\n"+list.getJSONObject("_sync_envelope").getString("document_id"));}
    static Job job(JSONObject list)throws Exception{return JOBS.get(key(list));}
    private static File root(Context c){return OfflineStorage.root(c);}
    private static AtomicFile index(Context c,String key){if(!key.matches("[0-9a-f]{64}"))throw new IllegalArgumentException("Invalid offline key");return new AtomicFile(new File(c.getFilesDir(),"library-offline-index/"+key+".json"));}
    private static final Object INDEX=new Object();
    // A 20,000-entry playlist can store roughly 1.5 MiB of song keys.
    private static final int MAX_INDEX_BYTES = 2 * 1024 * 1024;

    private static JSONObject read(AtomicFile file)throws Exception {
        synchronized(INDEX){
            try(InputStream in=file.openRead()){
                ByteArrayOutputStream bytes=new ByteArrayOutputStream();
                byte[] buffer=new byte[8192];
                int count;
                while((count=in.read(buffer))!=-1){
                    if(count>MAX_INDEX_BYTES-bytes.size())throw new IOException("Offline index is too large");
                    bytes.write(buffer,0,count);
                }
                return new JSONObject(bytes.toString("UTF-8"));
            }catch(FileNotFoundException absent){
                return null;
            }
        }
    }
    private static void write(AtomicFile file,JSONObject value)throws Exception {
        byte[] bytes=value.toString().getBytes(java.nio.charset.StandardCharsets.UTF_8);
        if(bytes.length>MAX_INDEX_BYTES)throw new IOException("Offline index is too large");
        synchronized(INDEX){
            File parent=file.getBaseFile().getParentFile();
            if(!parent.isDirectory()&&!parent.mkdirs())throw new IOException("Cannot save offline index");
            FileOutputStream out=file.startWrite();
            try{
                out.write(bytes);
                out.getFD().sync();
                file.finishWrite(out);
            }catch(Exception error){
                file.failWrite(out);
                throw error;
            }
        }
    }
    private static void delete(AtomicFile file){synchronized(INDEX){file.delete();}}
    private static AtomicFile pending(Context c,String key){return new AtomicFile(new File(index(c,key).getBaseFile().getPath()+".pending"));}
    private static File resume(Context c,String key){if(!key.matches("[0-9a-f]{64}"))throw new IllegalArgumentException("Invalid offline key");return new File(c.getFilesDir(),"library-offline-resume/"+key+".json");}
    static JSONObject partial(Context c,JSONObject list)throws Exception{return OfflineDownloadCheckpoint.progress(root(c),resume(c,key(list)));}
    static void discardPartial(Context c,JSONObject list)throws Exception{String key=key(list);Job job=JOBS.get(key);if(job!=null&&!job.done)throw new IOException("Cancel the active download first");OfflineDownloadCheckpoint.discard(root(c),resume(c,key));JOBS.remove(key);changed(key);}
    static JSONObject saved(Context c,JSONObject list)throws Exception{String key=key(list);JSONObject record=read(index(c,key));if(record==null)return null;File folder=folder(c,record);if(!folder.getName().startsWith("library-"+key+"-"))throw new IOException("Offline playlist index changed");return folder.isDirectory()?record:null;}
    private static File folder(Context c,JSONObject record)throws Exception{
        String name=record.getString("folder");if(!name.matches("library-[0-9a-f]{64}-[0-9a-f-]{36}"))throw new IOException("Invalid offline folder");File folder=new File(root(c),name);if(!folder.getCanonicalFile().getParentFile().equals(root(c).getCanonicalFile())||Files.isSymbolicLink(folder.toPath()))throw new IOException("Offline folder left app storage");return folder;
    }
    static List<MediaItem> items(Context c,JSONObject list)throws Exception {
        JSONObject current=PlaylistSync.current(c,list);
        JSONObject record=saved(c,current);if(record==null)throw new IOException("Download this playlist first");
        File directory=folder(c,record);JSONObject album=RadioOffline.album(directory);requireAlbum(c,current,album);
        List<MediaItem> downloaded=RadioOffline.items(directory);JSONArray keys=new JSONArray(),entries=album.getJSONArray("items");
        for(int index=0;index<entries.length();index++)keys.put(entries.getJSONObject(index).getString("track_key"));
        JSONObject envelope=current.getJSONObject("_sync_envelope");
        int[] order=PlaylistContentsEdits.offlineOrder(envelope.getJSONObject("document"),"smart".equals(envelope.getString("kind")),keys);
        List<MediaItem> selected=new ArrayList<>();for(int index:order)selected.add(downloaded.get(index));return selected;
    }
    /**
     * Songs picked for offline use (a selected-songs download) by track key.
     * A full download plays offline on its own; choosing Stream from server
     * for it still streams. Empty when there is no selected-songs download.
     */
    static Map<String,MediaItem> downloadedByTrackKey(Context c,JSONObject list){
        Map<String,MediaItem> out=new HashMap<>();
        try{
            JSONObject current=PlaylistSync.current(c,list);JSONObject record=saved(c,current);if(record==null||!record.optBoolean("selected_songs_only"))return out;
            File directory=folder(c,record);JSONObject album=RadioOffline.album(directory);requireAlbum(c,current,album);
            List<MediaItem> downloaded=RadioOffline.items(directory);JSONArray entries=album.getJSONArray("items");
            for(int i=0;i<entries.length()&&i<downloaded.size();i++)out.put(entries.getJSONObject(i).getString("track_key"),downloaded.get(i));
        }catch(Exception keepStreaming){/* No usable download: every song streams. */}
        return out;
    }
    private static void requireAlbum(Context c,JSONObject list,JSONObject album)throws Exception {
        JSONObject state=PlaylistSync.stateFor(c,list),source=album.getJSONObject("source");
        if(!state.getString("server_id").equals(source.getString("server_id"))||!state.getString("library_id").equals(source.getString("library_id"))
            ||!list.getJSONObject("_sync_envelope").getString("document_id").equals(album.getJSONObject("playlist").getString("id")))
            throw new IOException("Downloaded playlist identity changed; saved audio was kept");
    }
    static JSONObject contents(Context c,JSONObject list)throws Exception {
        JSONObject record=saved(c,list);if(record==null)return null;
        JSONObject album=RadioOffline.album(folder(c,record));requireAlbum(c,list,album);
        JSONObject state=PlaylistSync.stateFor(c,list),envelope=list.getJSONObject("_sync_envelope");
        JSONArray rows=new JSONArray(),entries=album.getJSONArray("items"),paths=album.getJSONObject("playlist").getJSONArray("tracks");
        Map<String,String> pathByKey=new HashMap<>();for(int index=0;index<paths.length();index++){String path=CastLibraryModel.path(paths.getString(index));pathByKey.put(PlaylistSyncModel.trackKey(path),path);}
        for(int index=0;index<entries.length();index++){
            JSONObject item=entries.getJSONObject(index),tags=item.optJSONObject("tags");String path=pathByKey.get(item.getString("track_key"));if(path==null)throw new IOException("Downloaded song reference is unavailable; audio was kept");JSONObject reference=new JSONObject()
                .put("library_id",state.getString("library_id")).put("track_key",item.getString("track_key")).put("relative_path",path);
            JSONObject analysis=item.optJSONObject("preparation");if(analysis!=null)analysis=analysis.optJSONObject("analysis");
            rows.put(new JSONObject().put("reference",reference).put("title",PlaylistContentsData.title(item.optString("title"),reference.getString("relative_path")))
                .put("artist",tags==null?"":tags.optString("artist")).put("duration",analysis==null?JSONObject.NULL:analysis.opt("duration")).put("included",true));
        }
        return new JSONObject().put("contents_version",1).put("selection_mode","playlist_contents").put("server_id",state.getString("server_id"))
            .put("library_id",state.getString("library_id")).put("playlist_id",envelope.getString("document_id")).put("kind",envelope.getString("kind"))
            .put("unavailable",0).put("tracks",rows);
    }
    static boolean isPublished(Context c,File candidate){String name=candidate.getName();if(!name.startsWith("library-"))return true;try{if(!name.matches("library-[0-9a-f]{64}-[0-9a-f-]{36}"))return false;JSONObject record=read(index(c,name.substring(8,72)));return record!=null&&folder(c,record).equals(candidate);}catch(Exception absent){return false;}}
    /** Called immediately before publishing a prepared selection on the main thread. */
    static void requireCurrent(Context c,List<MediaItem> items)throws IOException{
        File base=root(c);Map<File,Set<String>> checked=new HashMap<>();
        for(MediaItem item:items){if(item==null||item.localConfiguration==null)continue;android.net.Uri uri=item.localConfiguration.uri;if(!"file".equals(uri.getScheme())||uri.getPath()==null)continue;File audio=new File(uri.getPath()),folder=audio.getParentFile();if(folder==null||!folder.getName().startsWith("library-")||!base.equals(folder.getParentFile()))continue;
            if(!checked.containsKey(folder)){if(!isPublished(c,folder))throw new IOException("Offline copy changed. Tap Play again; current audio was kept.");try{Set<String> files=new HashSet<>();JSONArray saved=RadioOffline.album(folder).getJSONArray("items");for(int n=0;n<saved.length();n++)files.add(saved.getJSONObject(n).getString("file"));checked.put(folder,files);}catch(Exception error){throw new IOException("Offline playlist changed. Tap Play again.",error);}}
            if(!audio.isFile()||!checked.get(folder).contains(audio.getName()))throw new IOException("This song was removed from the offline playlist. Choose another song.");
        }
    }
    private static boolean references(MediaItem item,String prefix){return item!=null&&item.localConfiguration!=null&&item.localConfiguration.uri.toString().startsWith(prefix);}
    private static boolean inUse(Context c,File folder)throws Exception{return onMain(()->{
        String prefix=android.net.Uri.fromFile(folder).toString()+"/";Player player=PlaybackService.player();
        if(player!=null)for(int n=0;n<player.getMediaItemCount();n++)if(references(player.getMediaItemAt(n),prefix))return true;
        for(int n=0;n<4;n++)if(c.getSharedPreferences("dj",0).getString("prepared-uri-"+n,"").startsWith(prefix))return true;DjEngine dj=PlaybackService.existingDj();return dj!=null&&dj.usesOfflineFolder(prefix);
    });}
    private static <T>T onMain(Callable<T> action)throws Exception{if(Looper.myLooper()==Looper.getMainLooper())return action.call();FutureTask<T> task=new FutureTask<>(action);MAIN.post(task);return task.get();}
    static synchronized void start(Context context,JSONObject original)throws Exception{
        start(context,original,skippedSongs(context,original),false);
    }
    static Set<String> skippedSongs(Context context,JSONObject list)throws Exception {
        return new HashSet<>(context.getSharedPreferences("library-offline-selection",0)
                .getStringSet(key(list),Collections.emptySet()));
    }
    static synchronized void startSelected(Context context,JSONObject list,Set<String> skipped)throws Exception {
        start(context,list,skipped,true);
    }
    private static void start(Context context,JSONObject original,Set<String> skipped,boolean saveChoice)throws Exception{
        Context c=context.getApplicationContext();JSONObject list=new JSONObject(original.toString());String key=key(list);
        Set<String> choice = new HashSet<>(skipped);
        Job job = begin(c, list, key, choice, saveChoice, null);
        WORK.execute(() -> download(c, list, key, job, choice));
    }

    private static synchronized Job begin(Context c, JSONObject list, String key, Set<String> choice,
                                          boolean saveChoice, android.net.Network network) throws Exception {
        if(JOBS.values().stream().anyMatch(j->!j.done))throw new IOException("Another playlist is downloading. Wait or cancel it first.");
        OfflineStorage.requireRoom(c);JSONObject previous=saved(c,list);if(previous!=null&&inUse(c,folder(c,previous)))throw new IOException("Clear this offline copy from Player and DJ before updating it. Your current music is kept.");
        if(saveChoice&&!c.getSharedPreferences("library-offline-selection",0).edit().putStringSet(key,choice).commit())
            throw new IOException("Could not save the songs you chose. Try again.");
        Job job = new Job();
        job.wifi = network;
        JOBS.put(key, job);
        changed(key);
        return job;
    }
    static void cancel(JSONObject list)throws Exception{String key=key(list);Job job=job(list);if(job!=null&&!job.done){job.cancel.set(true);job.message="Cancelling…";okhttp3.Call call=job.call;if(call!=null)call.cancel();changed(key);}}
    private static void check(Context c,PlaylistSync.DownloadPlan plan,Job job)throws Exception{
        if (job.wifi != null && (!wifiUpdates(c) || !job.wifi.equals(wifi(c)))) {
            job.interrupted = true;
            job.cancel.set(true);
        }
        if(job.cancel.get())throw new IOException("Download cancelled");if(!PlaylistSync.downloadCurrent(c,plan))throw new IOException("Selected server changed. Previous offline copy kept.");}
    private static void download(Context c,JSONObject list,String key,Job job,Set<String> skipped){
        File stage=null,publishedFolder=null;OfflineDownloadCheckpoint checkpoint=null;boolean committed=false,journalOwned=false;JSONObject previous=null;
        try{
            File base=root(c);if(!base.isDirectory()&&!base.mkdirs())throw new IOException("Cannot create phone download folder");
            if(!stagesCleaned){OfflineDownloadCheckpoint.cleanAbandoned(base,new File(c.getFilesDir(),"library-offline-resume"));stagesCleaned=true;}
            JSONObject analysisStamp = PlaylistSync.analysisStamp(list);
            recover(c,key);PlaylistSync.DownloadPlan plan=PlaylistSync.downloadPlan(c,list,()->!job.cancel.get());check(c,plan,job);
            JSONObject old=saved(c,list),oldItems=new JSONObject();previous=old;if(old!=null){JSONArray items=RadioOffline.album(folder(c,old)).getJSONArray("items");for(int n=0;n<items.length();n++){JSONObject item=items.getJSONObject(n);oldItems.put(item.optString("track_key"),item);}}
            String server=plan.captured.getString("server_id"),library=plan.captured.getString("library_id"),address=plan.access.getString("base"),password=plan.access.getString("password");
            if (job.wifi != null && (old == null || plan.snapshot.unavailable > 0))
                throw new IOException("Some songs are unavailable. Your previous download was kept.");
            JSONArray paths=OfflineSongSelection.downloadPaths(plan.snapshot.paths,skipped);
            job.total=paths.length();
            if(job.total==0)throw new IOException("Choose at least one available song to download.");
            String selection=OfflineDownloadCheckpoint.hash(list.getString("_sync_binding")+"\n"+server+"\n"+library+"\n"+list.getJSONObject("_sync_envelope").getString("document_id")+"\n"+paths);
            checkpoint=OfflineDownloadCheckpoint.open(base,resume(c,key),selection,job.total);stage=checkpoint.stage;
            // Only reuse verified audio. Rebuild the cue merge and analysis from current data.
            Map<String, JSONObject> resumed = checkpoint.items(job.cancel::get);
            Map<String, JSONObject> copied = new HashMap<>();
            JSONArray entries = new JSONArray(), conflicts = new JSONArray();
            List<Runnable> cueMigrations = new ArrayList<>();
            Set<String> migrated = new HashSet<>();
            long bytes = 0;
            int analyzed = 0;
            while (job.completed < job.total && resumed.containsKey(paths.getString(job.completed))) job.completed++;
            changed(key);
            for(int n=0;n<job.total;n++){
                check(c,plan,job);if(n%5==4)OfflineStorage.requireRoom(c);String path=paths.getString(n),trackKey=PlaylistSyncModel.trackKey(path);JSONObject item=copied.get(path);
                job.message="Downloading · "+job.completed+" of "+job.total+" songs";changed(key);
                if(item==null){
                    String extension=path.substring(path.lastIndexOf('.')+1);if(!extension.matches("[A-Za-z0-9]{1,8}"))extension="audio";
                    String filename="track-"+OfflineDownloadCheckpoint.hash(path)+"."+extension;File audio=new File(stage,filename);
                    JSONObject metadata=metadata(address,password,server,library,path,job);
                    JSONObject prior = oldItems.optJSONObject(trackKey);
                    PrivateFileTransfer.Result transfer = null;
                    JSONObject partial = resumed.remove(path);
                    if (partial != null) {
                        if (!filename.equals(partial.getString("file")))
                            throw new IOException("The saved song has changed. Restart the download.");
                        long size = partial.getLong("bytes");
                        String hash = partial.getString("sha256");
                        if (size == metadata.getLong("bytes") && hash.equalsIgnoreCase(metadata.getString("sha256"))) {
                            transfer = new PrivateFileTransfer.Result(size, hash);
                        } else {
                            // This is a verified file in the private staging area, never the active copy.
                            Files.delete(audio.toPath());
                        }
                    }
                    long maximum = Math.min(536870912L, stage.getUsableSpace() - 67108864L);
                    if (transfer == null && maximum < metadata.getLong("bytes"))
                        throw new IOException("Not enough free storage on this phone");
                    if (transfer == null && old != null && prior != null && filename.equals(prior.optString("file"))) {
                        transfer = PrivateFileTransfer.reuse(new File(folder(c, old), filename), audio,
                                metadata.getLong("bytes"), metadata.getString("sha256"), maximum, job.cancel::get);
                    }
                    if (transfer == null) {
                        String url = android.net.Uri.parse(address).buildUpon().path("/api/player/audio")
                                .appendQueryParameter("library_id", library).appendQueryParameter("path", path)
                                .appendQueryParameter("download", "true").build().toString();
                        okhttp3.Call call = PrivateLibraryHttp.create(address, password, server, library, url)
                                .newCall(new okhttp3.Request.Builder().url(url).build());
                        job.call = call;
                        if (job.cancel.get()) call.cancel();
                        try (okhttp3.Response response = call.execute()) {
                            if (response.code() != 200 || response.body() == null)
                                throw new IOException("Server could not send a song. Retry when connected.");
                            try (InputStream input = response.body().byteStream()) {
                                transfer = PrivateFileTransfer.copy(input, audio, response.body().contentLength(),
                                        maximum, job.cancel::get, count -> {});
                            }
                        } finally {
                            job.call = null;
                        }
                    }
                    android.media.MediaMetadataRetriever verify=new android.media.MediaMetadataRetriever();String title,artist,album;
                    try{verify.setDataSource(audio.toString());String duration=verify.extractMetadata(android.media.MediaMetadataRetriever.METADATA_KEY_DURATION);if(duration==null||Long.parseLong(duration)<=0)throw new IOException("A downloaded song is not playable");title=verify.extractMetadata(android.media.MediaMetadataRetriever.METADATA_KEY_TITLE);artist=verify.extractMetadata(android.media.MediaMetadataRetriever.METADATA_KEY_ARTIST);album=verify.extractMetadata(android.media.MediaMetadataRetriever.METADATA_KEY_ALBUM);}finally{verify.release();}
                    if(!transfer.sha256.equalsIgnoreCase(metadata.getString("sha256"))||transfer.bytes!=metadata.getLong("bytes"))throw new IOException("Song changed while downloading; previous copy kept. Retry.");
                    boolean unchanged=prior!=null&&transfer.sha256.equals(OfflineSongMetadata.checksum(prior));String mediaId=unchanged?prior.getString("media_id"):"library-"+key+"-"+trackKey+"-"+transfer.sha256.substring(0,12);
                    item=new JSONObject().put("file",filename).put("title",title==null?plan.snapshot.titles.optString(path,path.substring(path.lastIndexOf('/')+1)):title).put("track_key",trackKey).put("media_id",mediaId).put("bytes",transfer.bytes).put("tags",new JSONObject().put("artist",artist==null?"":artist).put("album",album==null?"":album)).put("preparation",unchanged?prior.optJSONObject("preparation"):new JSONObject().put("source_sha256",transfer.sha256));
                    OfflineSongMetadata.mergePreparation(item,unchanged?prior:null,metadata,transfer.sha256,trackKey,conflicts);
                    item.put("analysis_available",OfflineAnalysis.ready(metadata));
                    copied.put(path,item);bytes+=transfer.bytes;
                    checkpoint.record(path,item);
                }
                JSONObject prior=oldItems.optJSONObject(trackKey);if(prior!=null&&OfflineSongMetadata.checksum(item).equals(OfflineSongMetadata.checksum(prior))&&migrated.add(path))cueMigrations.add(PhoneCues.migration(c,item.getString("media_id"),prior.optJSONObject("preparation")==null?new JSONObject():prior.getJSONObject("preparation"),item.getJSONObject("remote_preparation"),conflicts));
                if(item.optBoolean("analysis_available"))analyzed++;entries.put(item);job.completed=Math.max(job.completed,n+1);checkpoint.progress(job.completed);changed(key);
            }
            check(c,plan,job);
            if (job.wifi != null) {
                JSONObject current = PlaylistSync.current(c, list);
                if (current.optBoolean("_sync_pending") || current.optBoolean("_sync_blocked")
                        || !PlaylistSyncModel.equal(current.getJSONObject("_sync_envelope").opt("revision"),
                                list.getJSONObject("_sync_envelope").opt("revision"))) {
                    job.interrupted = true;
                    job.cancel.set(true);
                    throw new IOException("The playlist changed during the update.");
                }
            }
            JSONObject envelope=list.getJSONObject("_sync_envelope"),source=new JSONObject().put("server_id",server).put("library_id",library);
            JSONObject album=new JSONObject().put("version",2).put("name",list.getString("name")).put("source",source).put("playlist",new JSONObject().put("id",envelope.getString("document_id")).put("name",list.getString("name")).put("tracks",plan.snapshot.paths)).put("items",entries).put("conflicts",conflicts).put("offline_changes","local_only");
            CatalogStore.put(new File(stage,"ampdj/catalog.ampdb"),"offline-playlist",album.toString());
            publishedFolder=new File(base,"library-"+key+"-"+UUID.randomUUID());write(pending(c,key),new JSONObject().put("stage",stage.getName()).put("next",new JSONObject().put("folder",publishedFolder.getName())).put("previous",old==null?JSONObject.NULL:old));journalOwned=true;Files.move(stage.toPath(),publishedFolder.toPath(),StandardCopyOption.ATOMIC_MOVE);
            JSONObject record=new JSONObject().put("folder",publishedFolder.getName()).put("count",job.total).put("bytes",bytes).put("analysis_count",analyzed).put("analysis_at_download",analysisStamp).put("revision",envelope.opt("revision")).put("track_keys",trackKeys(entries)).put("selected_songs_only",job.total!=plan.snapshot.paths.length());
            OfflineChangeCounts.afterDownload(old, record);
            onMain(()->{check(c,plan,job);if(old!=null&&inUse(c,folder(c,old)))throw new IOException("Offline copy is loaded in Player or DJ. Clear it before updating; previous copy kept.");PlaylistSync.commitDownload(c,plan,()->write(index(c,key),record));for(Runnable migration:cueMigrations)migration.run();return null;});
            committed=true;job.message="Available offline";try{checkpoint.finish(publishedFolder);}catch(Exception cleanup){job.error="Download complete; some temporary records could not be removed yet.";}
        }catch(Exception error){job.error=job.cancel.get()?"Download cancelled. Previous offline copy kept.":friendly(error);job.message="Download stopped";}
        finally{boolean clean=true;if(stage!=null&&stage.exists()&&(committed||job.cancel.get()))clean=removeTree(stage);try{if(job.cancel.get()&&checkpoint!=null)OfflineDownloadCheckpoint.discard(root(c),resume(c,key));if(!committed&&publishedFolder!=null)clean=removeTree(publishedFolder)&&clean;if(committed&&previous!=null)clean=removeTree(folder(c,previous))&&clean;if(clean&&journalOwned)delete(pending(c,key));else if(!clean&&job.error.isEmpty())job.error="Some old download files could not be removed. Cleanup will retry next time.";}catch(Exception cleanup){if(job.error.isEmpty())job.error="Download cleanup will retry next time.";}job.done=true;REVISION.incrementAndGet();changed(key);}
    }
    private static void recover(Context c,String key)throws Exception{
        JSONObject journal=read(pending(c,key));if(journal==null)return;JSONObject current=read(index(c,key)),next=journal.getJSONObject("next"),old=journal.optJSONObject("previous");File nextFolder=folder(c,next);if(old!=null&&(current==null||!current.getString("folder").equals(nextFolder.getName())&&!current.getString("folder").equals(old.getString("folder"))))throw new IOException("Offline index needs recovery. Saved audio was retained.");
        if(!nextFolder.getName().startsWith("library-"+key+"-"))throw new IOException("Offline recovery index changed");
        File discard=current!=null&&current.getString("folder").equals(nextFolder.getName())?(old==null?null:folder(c,old)):nextFolder;
        if(discard!=null){if(!discard.getName().startsWith("library-"+key+"-"))throw new IOException("Offline recovery folder changed");if(onMain(()->inUse(c,discard)))throw new IOException("Clear the previous offline copy from Player and DJ before updating it");if(!removeTree(discard))throw new IOException("Could not clean up an interrupted download");}
        String stage=journal.optString("stage");if(!stage.isEmpty()){if(!stage.matches("\\.library-pending-[0-9a-f-]{36}"))throw new IOException("Invalid download recovery folder");if(!removeTree(new File(root(c),stage)))throw new IOException("Could not clean up an interrupted download");}delete(pending(c,key));
    }
    private static JSONObject metadata(String address,String password,String server,String library,String path,Job job)throws Exception{
        String url=android.net.Uri.parse(address).buildUpon().path("/api/player/metadata").appendQueryParameter("library_id",library).appendQueryParameter("path",path).build().toString();
        okhttp3.Call call=PrivateLibraryHttp.create(address,password,server,library,url).newCall(new okhttp3.Request.Builder().url(url).build());job.call=call;if(job.cancel.get())call.cancel();
        try(okhttp3.Response response=call.execute()){
            if(response.code()!=200||response.body()==null)throw new IOException(response.code()==404?"Update this server to download songs with analysis.":"Server could not send song analysis. Previous offline copy kept.");
            ByteArrayOutputStream bytes=new ByteArrayOutputStream();try(InputStream in=response.body().byteStream()){byte[] buffer=new byte[8192];int n;while((n=in.read(buffer))!=-1){if(job.cancel.get())throw new IOException("Download cancelled");if(bytes.size()+n>4*1024*1024)throw new IOException("Song analysis exceeds download limit");bytes.write(buffer,0,n);}}
            JSONObject value=new JSONObject(bytes.toString("UTF-8"));
            if(!server.equals(value.optString("server_id"))||!library.equals(value.optString("library_id"))||!path.equals(value.optString("path"))||!PlaylistSyncModel.trackKey(path).equals(value.optString("track_key")))throw new IOException("Server song identity changed; previous copy kept.");
            if(!value.optString("sha256").matches("[A-Fa-f0-9]{64}")||value.optLong("bytes",-1)<1||value.optJSONObject("preparation")==null)throw new IOException("Server returned incomplete song analysis");
            return value;
        }finally{job.call=null;}
    }
    private static String friendly(Exception e){Throwable cause=e instanceof ExecutionException?e.getCause():e;for(Throwable nested=cause;nested!=null;nested=nested.getCause())if(nested instanceof java.net.SocketException||nested instanceof java.net.SocketTimeoutException||nested instanceof java.net.UnknownHostException||nested instanceof EOFException)return "Connection interrupted. Completed songs are kept; tap Resume download when connected.";return cause.getMessage()==null?"Download paused. Completed songs and the previous offline copy are kept.":cause.getMessage();}
    private static JSONArray trackKeys(JSONArray items){JSONArray keys=new JSONArray();for(int n=0;n<items.length();n++){String key=items.optJSONObject(n)==null?"":items.optJSONObject(n).optString("track_key");if(!key.isEmpty())keys.put(key);}return keys;}
    static int newOnServer(JSONObject list,JSONObject saved){return OfflineFreshness.newOnServer(list,saved);}
    static void confirmRemoval(android.app.Activity activity,JSONObject list,Runnable refresh)throws Exception{
        JSONObject record=saved(activity,list);
        if(record==null){refresh.run();return;}
        File target=folder(activity,record);
        boolean loaded=inUse(activity,target);
        String message=(loaded?"Songs from this download will stop and be cleared from Player and DJ. ":"")
            +"The server playlist, original music and other downloads stay in place.";
        new android.app.AlertDialog.Builder(activity)
            .setTitle("Remove "+list.optString("name","this playlist")+" from this phone?")
            .setMessage(message)
            .setNegativeButton("Keep",null)
            .setPositiveButton(loaded?"Stop and remove":"Remove download",(dialog,which)->{
                try{remove(activity,list,target,loaded);refresh.run();}
                catch(Exception error){
                    new android.app.AlertDialog.Builder(activity).setTitle("Couldn’t remove download")
                        .setMessage(PlainError.message(error)).setPositiveButton("OK",null).show();
                }
            }).show();
    }

    private static void detachDownload(Context c,File folder)throws Exception{
        String prefix=android.net.Uri.fromFile(folder).toString()+"/";
        DjEngine dj=PlaybackService.existingDj();
        if(dj!=null)dj.detachDownload(prefix);
        android.content.SharedPreferences prefs=c.getSharedPreferences("dj",0);
        android.content.SharedPreferences.Editor edit=prefs.edit();
        for(int n=0;n<4;n++){
            if(!prefs.getString("prepared-uri-"+n,"").startsWith(prefix))continue;
            for(String field:new String[]{"uri","id","title","position","metadata"})edit.remove("prepared-"+field+"-"+n);
        }
        edit.apply();
        Player player=PlaybackService.player();
        if(player==null)return;
        if(references(player.getCurrentMediaItem(),prefix))player.pause();
        // Remove contiguous ranges in reverse so other queue entries keep their order.
        for(int end=player.getMediaItemCount();end>0;){
            int first=end;
            while(first>0&&references(player.getMediaItemAt(first-1),prefix))first--;
            if(first<end)player.removeMediaItems(first,end);
            end=first-1;
        }
    }

    static void remove(Context context,JSONObject list)throws Exception{
        remove(context,list,null,false);
    }

    private static void remove(Context context,JSONObject list,File expected,boolean stop)throws Exception{
        Context c=context.getApplicationContext();
        Job job=job(list);
        if(job!=null&&!job.done)throw new IOException("Cancel the download first.");
        JSONObject record=saved(c,list);
        if(record==null)return;
        File folder=folder(c,record);
        if(expected!=null&&!expected.equals(folder))throw new IOException("The download changed. Try again.");
        String key=key(list);
        if(read(pending(c,key))!=null)throw new IOException("Retry the interrupted download before removing its copy.");
        onMain(()->{
            Job current=job(list);
            if(current!=null&&!current.done)throw new IOException("Cancel the download first.");
            if(!isPublished(c,folder))throw new IOException("The download changed. Try again.");
            if(stop)detachDownload(c,folder);
            if(inUse(c,folder))throw new IOException("This download is in use. Choose Remove download again to stop it.");
            write(pending(c,key),new JSONObject().put("next",record).put("previous",JSONObject.NULL));
            delete(index(c,key));
            REVISION.incrementAndGet();
            JOBS.remove(key);
            WORK.execute(()->{if(removeTree(folder))delete(pending(c,key));changed(key);});
            changed(key);
            return null;
        });
    }
    private static boolean removeTree(File file){boolean clean=true;if(!Files.isSymbolicLink(file.toPath())){File[] children=file.listFiles();if(children!=null)for(File child:children)clean=removeTree(child)&&clean;}return (!Files.exists(file.toPath(),LinkOption.NOFOLLOW_LINKS)||file.delete())&&clean;}
}
