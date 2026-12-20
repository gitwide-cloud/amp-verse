package cloud.gitwide.ampverse;

import android.content.Context;
import android.database.Cursor;
import android.net.Uri;
import android.provider.OpenableColumns;
import android.util.AtomicFile;
import androidx.media3.common.MediaItem;
import java.io.*;
import java.net.Proxy;
import java.security.MessageDigest;
import java.util.*;
import java.util.concurrent.*;
import java.util.concurrent.atomic.AtomicBoolean;
import java.util.function.BooleanSupplier;
import okhttp3.*;
import org.json.*;

/** One finite pass over phone originals, with bounded per-file transfers and durable checkpoints. */
final class PlaylistSyncMusic {
    private static final ExecutorService WORK=Executors.newSingleThreadExecutor();
    private static final AtomicBoolean RUNNING=new AtomicBoolean();
    private static final Object ADMISSION=new Object();
    private static boolean pendingChange;
    private static volatile Call active;
    static volatile String status="";
    private static final long MAX=512L*1024*1024;
    interface Published { void accept(String path,String mediaId,String title)throws Exception; }
    static void cancel(){Call call=active;if(call!=null)call.cancel();}
    static void wake(Context context,JSONObject access,BooleanSupplier wanted,Published published){
        synchronized(ADMISSION){if(RUNNING.get()){pendingChange=true;return;}RUNNING.set(true);pendingChange=false;}
        Context c=context.getApplicationContext();
        WORK.execute(()->{try{status="Checking phone music backups…";PlaylistSync.musicChanged();
            // Counts on every device's card come from this list: share what is known before the
            // (possibly hours-long) pass, and again after it, even when the pass stops early.
            try{shareCatalog(c,access,wanted);}catch(Exception ignored){/* Shared again after the pass. */}
            run(c,access,wanted,published);status="Phone originals retained · Backup check complete";}catch(Exception error){
            status=wanted.getAsBoolean()?"Music backup waiting · "+(error.getMessage()==null?"Retry on the next sync":error.getMessage()):"Music backup paused · Originals retained";
        }finally{
            try{if(wanted.getAsBoolean())shareCatalog(c,access,wanted);}catch(Exception ignored){/* Shared again on the next sync. */}
            active=null;boolean again;synchronized(ADMISSION){RUNNING.set(false);again=pendingChange;pendingChange=false;}PlaylistSync.musicChanged();if(again&&wanted.getAsBoolean())PlaylistSync.wake(c);}});
    }
    private static void check(BooleanSupplier wanted)throws IOException {if(!wanted.getAsBoolean())throw new IOException("Music backup paused; originals retained");}
    private static AtomicFile file(Context c){return new AtomicFile(new File(c.getNoBackupFilesDir(),"music-backup-state.json"));}
    private static JSONObject read(Context c)throws Exception {
        try(InputStream in=file(c).openRead()){ByteArrayOutputStream bytes=new ByteArrayOutputStream();byte[] b=new byte[8192];int n;while((n=in.read(b))!=-1){if(bytes.size()+n>16*1024*1024)throw new IOException("Backup state limit");bytes.write(b,0,n);}return PreparationJsonBounds.object(bytes.toString("UTF-8"));}
        catch(FileNotFoundException absent){return new JSONObject().put("sources",new JSONObject()).put("cursor",0);}
    }
    private static void save(Context c,JSONObject state)throws Exception {
        AtomicFile file=file(c);FileOutputStream out=file.startWrite();
        try{byte[] bytes=state.toString().getBytes(java.nio.charset.StandardCharsets.UTF_8);if(bytes.length>16*1024*1024)throw new IOException("Backup state limit");out.write(bytes);out.getFD().sync();file.finishWrite(out);}catch(Exception e){file.failWrite(out);throw e;}
    }
    private static long[] stat(Context c,Uri uri){
        if("file".equals(uri.getScheme())){File f=new File(uri.getPath());return new long[]{f.length(),f.lastModified()};}
        try(Cursor cursor=c.getContentResolver().query(uri,new String[]{OpenableColumns.SIZE,"date_modified"},null,null,null)){
            if(cursor!=null&&cursor.moveToFirst())return new long[]{cursor.isNull(0)?-1:cursor.getLong(0),cursor.isNull(1)?0:cursor.getLong(1)};
        }catch(Exception ignored){}
        try(android.content.res.AssetFileDescriptor descriptor=c.getContentResolver().openAssetFileDescriptor(uri,"r")){
            return new long[]{descriptor==null?-1:descriptor.getLength(),0};
        }catch(Exception ignored){return new long[]{-1,0};}
    }
    private static InputStream open(Context c,Uri uri)throws IOException {
        InputStream input=c.getContentResolver().openInputStream(uri);if(input==null)throw new IOException("Phone source unavailable");return input;
    }
    private static String digest(Context c,Uri uri,BooleanSupplier wanted)throws Exception{
        MessageDigest digest=MessageDigest.getInstance("SHA-256");long size=0;
        try(InputStream in=open(c,uri)){byte[] buffer=new byte[65536];int n;while((n=in.read(buffer))!=-1){check(wanted);size+=n;if(size>MAX)throw new IOException("Song exceeds backup limit");digest.update(buffer,0,n);}}
        StringBuilder value=new StringBuilder();for(byte b:digest.digest())value.append(String.format(Locale.ROOT,"%02x",b&255));return value.toString();
    }
    private static void verifyIdentity(Context c,OkHttpClient client,Request selected,BooleanSupplier wanted)throws Exception{
        check(wanted);Request publicRequest=new Request.Builder().url(selected.url().newBuilder().encodedPath("/api/status").query(null).build()).get().build();
        Call call=client.newCall(publicRequest);active=call;
        try(Response response=call.execute()){
            if(response.code()!=200||response.body()==null)throw new IOException("Library identity is unavailable; backup retained for retry");
            ByteArrayOutputStream bytes=new ByteArrayOutputStream();
            try(InputStream in=response.body().byteStream()){byte[] buffer=new byte[1024];int n;while((n=in.read(buffer))!=-1){check(wanted);if(bytes.size()+n>65536)throw new IOException("Invalid Library identity");bytes.write(buffer,0,n);}}
            JSONObject identity=PreparationJsonBounds.object(bytes.toString("UTF-8"));
            if(!Objects.equals(selected.header("x-amp-server"),identity.optString("server_id"))||!Objects.equals(selected.header("x-amp-library"),identity.optString("library_id")))throw new IOException("Library identity changed; saved access code was not sent");
            // Pair only with servers that offer it; a paired phone needs no password here.
            JSONObject caps=identity.optJSONObject("capabilities");if(caps!=null&&caps.optInt("device_pairing")>0)DeviceKey.ensurePaired(c,selected.url().newBuilder().encodedPath("/").query(null).build().toString().replaceAll("/+$",""),identity.optString("server_id"));
        }finally{active=null;}
        check(wanted);
    }
    private static JSONObject exchange(Context c,OkHttpClient client,Request request,BooleanSupplier wanted)throws Exception{return exchange(c,client,request,wanted,8192);}
    private static JSONObject exchange(Context c,OkHttpClient client,Request request,BooleanSupplier wanted,int limit)throws Exception{
        verifyIdentity(c,client,request,wanted);check(wanted);Call call=client.newCall(request);active=call;
        try(Response response=call.execute()){
            if(response.code()==404)throw new IOException("This Library server does not support music backup; no alternate route was used");
            if(response.code()!=200||response.body()==null)throw new IOException("Music backup HTTP "+response.code());
            ByteArrayOutputStream bytes=new ByteArrayOutputStream();try(InputStream in=response.body().byteStream()){byte[] buffer=new byte[1024];int n;while((n=in.read(buffer))!=-1){check(wanted);if(bytes.size()+n>limit)throw new IOException("Invalid backup response");bytes.write(buffer,0,n);}}
            check(wanted);return PreparationJsonBounds.object(bytes.toString("UTF-8"));
        }finally{active=null;}
    }
    /** The file's display name only, percent-encoded; the server uses it for untagged songs. */
    private static String uploadName(Context c,Uri uri){String name="";try(android.database.Cursor q=c.getContentResolver().query(uri,new String[]{android.provider.OpenableColumns.DISPLAY_NAME},null,null,null)){if(q!=null&&q.moveToFirst())name=q.getString(0);}catch(Exception ignored){}if(name==null||name.isEmpty())name=uri.getLastPathSegment()==null?"":uri.getLastPathSegment();int slash=name.lastIndexOf('/');if(slash>=0)name=name.substring(slash+1);if(name.length()>200)name=name.substring(0,200);try{return java.net.URLEncoder.encode(name,"UTF-8").replace("+","%20");}catch(Exception e){return "";}}
    private static String extension(Context c,Uri uri){
        String name=uri.getLastPathSegment();
        try(Cursor cursor=c.getContentResolver().query(uri,new String[]{OpenableColumns.DISPLAY_NAME},null,null,null)){if(cursor!=null&&cursor.moveToFirst())name=cursor.getString(0);}catch(Exception ignored){}
        String ext=name!=null&&name.contains(".")?name.substring(name.lastIndexOf('.')+1).toLowerCase(Locale.ROOT):"";
        if(Arrays.asList("mp3","wav","flac","ogg","opus","m4a","m4b","aac").contains(ext))return ext;
        String mime=c.getContentResolver().getType(uri);
        if("audio/mpeg".equals(mime))return "mp3";if("audio/flac".equals(mime))return "flac";if("audio/wav".equals(mime)||"audio/x-wav".equals(mime))return "wav";if("audio/mp4".equals(mime))return "m4a";if("audio/ogg".equals(mime))return "ogg";
        return "";
    }
    private static void run(Context c,JSONObject access,BooleanSupplier wanted,Published published)throws Exception{
        List<MediaItem> songs=LibraryStore.read(c);if(songs.isEmpty())return;
        JSONObject state=read(c),sources=state.getJSONObject("sources");
        int cursor=Math.floorMod(state.optInt("cursor"),songs.size()),visited=0,transfers=0;
        String base=access.getString("base"),server=access.getString("server_id"),library=access.getString("library_id"),password=access.getString("password");
        HttpUrl origin=HttpUrl.get(base);
        if(!origin.username().isEmpty()||!origin.password().isEmpty()||!origin.encodedPath().equals("/")||origin.query()!=null)throw new IOException("Invalid selected backup authority");
        OkHttpClient client=new OkHttpClient.Builder().proxy(Proxy.NO_PROXY).followRedirects(false).followSslRedirects(false).connectTimeout(5,TimeUnit.SECONDS).readTimeout(20,TimeUnit.SECONDS).callTimeout(10,TimeUnit.MINUTES).build();
        // Songs picked for a playlist before their backup go first.
        Set<String> first=priority(c);
        if(!first.isEmpty()){for(MediaItem item:songs){if(!first.contains(item.mediaId))continue;check(wanted);
            backUpOne(c,item,sources,server,library,password,origin,client,wanted,published,true);first.remove(item.mediaId);transfers++;}
            priority(c,first);if(transfers>0)save(c,state);}
        while(visited<songs.size()){
            check(wanted);MediaItem item=songs.get(cursor);int next=(cursor+1)%songs.size();visited++;
            int done=backUpOne(c,item,sources,server,library,password,origin,client,wanted,published,false);
            cursor=next;state.put("cursor",cursor);
            if(done>0){transfers++;if(transfers%8==0){save(c,state);status="Checked "+visited+" of "+songs.size()+" phone songs · Originals retained";PlaylistSync.musicChanged();}}
        }
        state.put("cursor",cursor);if(transfers>0)save(c,state);
    }
    /**
     * Backs up one phone song. Returns -1 when it can't be backed up (not a
     * phone original, unreadable), 0 when it was checked recently and is on
     * the server, 1 when the server confirmed it now.
     */
    private static int backUpOne(Context c,MediaItem item,JSONObject sources,String server,String library,String password,HttpUrl origin,OkHttpClient client,BooleanSupplier wanted,Published published,boolean announce)throws Exception{
            if(item.localConfiguration==null)return -1;
            Uri uri=item.localConfiguration.uri;
            // Private Cast/offline downloads are not phone Library originals.
            if(!"content".equals(uri.getScheme())&&!"file".equals(uri.getScheme()))return -1;
            if("file".equals(uri.getScheme())&&uri.getPath()!=null&&uri.getPath().startsWith(OfflineStorage.root(c).getPath()+"/"))return -1;
            long[] stat=stat(c,uri);if(stat[0]<=0||stat[0]>MAX)return -1;
            String identity=PlaylistSync.hash(uri.toString()),binding=PlaylistSync.hash(server+"\n"+library);
            JSONObject cached=sources.optJSONObject(identity);
            boolean same=cached!=null&&cached.optLong("size",-1)==stat[0]&&cached.optLong("modified",-1)==stat[1];
            boolean recent=same&&System.currentTimeMillis()-cached.optLong("checked")<86400000;
            JSONObject destinations=same?cached.optJSONObject("destinations"):null;
            JSONObject target=destinations==null?null:destinations.optJSONObject(binding);
            if(recent&&target!=null){
                // A song picked for a playlist is announced even when it was already on the server.
                if(announce&&!target.optString("relative_path").isEmpty())published.accept(target.getString("relative_path"),item.mediaId,String.valueOf(item.mediaMetadata.title));
                return 0;
            }
            String ext=extension(c,uri);if(ext.isEmpty())return -1;
            String hash=same&&stat[1]>0?cached.getString("sha256"):digest(c,uri,wanted);
            JSONObject query=new JSONObject().put("sha256",hash).put("size",stat[0]);
            Request.Builder headers=new Request.Builder().header("x-amp-password",password).header("x-amp-server",server).header("x-amp-library",library);
            JSONObject reply=exchange(c,client,signed(headers,"POST","/api/library/ingest/lookup").url(origin.newBuilder().encodedPath("/api/library/ingest/lookup").build()).post(RequestBody.create(MediaType.parse("application/json"),query.toString())).build(),wanted);
            if(!reply.optBoolean("present")){
                RequestBody audio=new RequestBody(){
                    @Override public MediaType contentType(){return MediaType.parse("application/octet-stream");}
                    @Override public long contentLength(){return stat[0];}
                    @Override public void writeTo(okio.BufferedSink sink)throws IOException{long sent=0;try(InputStream in=open(c,uri)){byte[] buffer=new byte[65536];int n;while((n=in.read(buffer))!=-1){check(wanted);sent+=n;if(sent>stat[0])throw new IOException("Phone source changed");sink.write(buffer,0,n);}if(sent!=stat[0])throw new IOException("Phone source changed");}}
                };
                reply=exchange(c,client,signed(headers,"PUT","/api/library/ingest/"+hash).url(origin.newBuilder().encodedPath("/api/library/ingest/"+hash).build()).header("x-amp-content-size",Long.toString(stat[0])).header("x-amp-extension",ext).header("x-amp-filename",uploadName(c,uri)).put(audio).build(),wanted);
            }
            if(reply==null||!reply.optBoolean("present")||!hash.equals(reply.optString("sha256"))||!library.equals(reply.optString("library_id"))||!server.equals(reply.optString("server_id")))throw new IOException("Backup identity changed");
            // Content publication is confirmed independently from preparation. A
            // completed or failed analysis must not cause another original upload.
            String path=reply.getString("relative_path");
            if(path.isEmpty()||path.startsWith("/")||path.contains("\\")||path.contains(":")||Arrays.asList(path.split("/",-1)).contains(".."))throw new IOException("Invalid backup path");
            check(wanted);published.accept(path,item.mediaId,String.valueOf(item.mediaMetadata.title));
            if(destinations==null)destinations=new JSONObject();
            destinations.put(binding,new JSONObject().put("relative_path",path));
            sources.put(identity,new JSONObject().put("size",stat[0]).put("modified",stat[1]).put("sha256",hash).put("checked",System.currentTimeMillis()).put("destinations",destinations));
            return 1;
    }
    private static final String PRIORITY="music-backup-first";
    /** Phone songs to back up before the rest (picked for a playlist). */
    static Set<String> priority(Context c){return new HashSet<>(c.getSharedPreferences(PRIORITY,0).getStringSet("ids",new HashSet<>()));}
    static void priority(Context c,Set<String> ids){c.getSharedPreferences(PRIORITY,0).edit().putStringSet("ids",new HashSet<>(ids)).apply();}
    static void backUpFirst(Context c,String mediaId){Set<String> ids=priority(c);ids.add(mediaId);priority(c,ids);}
    /**
     * Sends title, artist, album, tempo, key and content hash for each Library
     * song (never audio) so other devices can list them. Runs after a backup
     * pass, through the same identity-checked exchange.
     */
    private static void shareCatalog(Context c,JSONObject access,BooleanSupplier wanted)throws Exception{
        // An empty phone still shares its (empty) list and fetches every device's counts.
        List<MediaItem> songs=LibraryStore.read(c);
        JSONObject sources=read(c).getJSONObject("sources");
        String base=access.getString("base"),server=access.getString("server_id"),library=access.getString("library_id"),password=access.getString("password");
        HttpUrl origin=HttpUrl.get(base);
        if(!origin.username().isEmpty()||!origin.password().isEmpty()||!origin.encodedPath().equals("/")||origin.query()!=null)throw new IOException("Invalid selected backup authority");
        OkHttpClient client=new OkHttpClient.Builder().proxy(Proxy.NO_PROXY).followRedirects(false).followSslRedirects(false).connectTimeout(5,TimeUnit.SECONDS).readTimeout(20,TimeUnit.SECONDS).callTimeout(2,TimeUnit.MINUTES).build();
        android.content.SharedPreferences details=c.getSharedPreferences("phone-track-details",0);
        JSONArray list=new JSONArray();
        for(MediaItem item:songs){
            if(list.length()>=100000)break;
            JSONObject song=new JSONObject().put("id",item.mediaId).put("title",String.valueOf(item.mediaMetadata.title==null?"":item.mediaMetadata.title));
            if(item.mediaMetadata.artist!=null)song.put("artist",item.mediaMetadata.artist.toString());
            if(item.mediaMetadata.albumTitle!=null)song.put("album",item.mediaMetadata.albumTitle.toString());
            double bpm=PhonePlaylists.bpm(c,item);if(bpm>0)song.put("bpm",bpm);
            String key=details.getString(item.mediaId+":key","");if(!key.isEmpty())song.put("key",key);
            if(item.localConfiguration!=null){Uri uri=item.localConfiguration.uri;JSONObject known=sources.optJSONObject(PlaylistSync.hash(uri.toString()));if(known!=null&&known.has("sha256"))song.put("sha256",known.optString("sha256"));
                if("file".equals(uri.getScheme())&&uri.getPath()!=null&&uri.getPath().startsWith(OfflineStorage.root(c).getPath()+"/"))song.put("offline_copy",true);}
            list.put(song);
        }
        Request.Builder headers=new Request.Builder().header("x-amp-password",password).header("x-amp-server",server).header("x-amp-library",library);
        String path="/api/library/devices/catalog";
        Exception shareFailed=null;
        try{exchange(c,client,signed(headers,"PUT",path).url(origin.newBuilder().encodedPath(path).build()).put(RequestBody.create(MediaType.parse("application/json"),new JSONObject().put("songs",list).toString())).build(),wanted);}
        catch(Exception e){shareFailed=e;/* Other devices' counts can still be fetched. */}
        // What every paired device has backed up on this server, kept for the Library Devices page.
        String devices="/api/library/devices";
        JSONObject reply=exchange(c,client,signed(headers,"GET",devices).url(origin.newBuilder().encodedPath(devices).build()).get().build(),wanted,262144);
        JSONArray rows=reply.optJSONArray("devices");if(rows==null)rows=new JSONArray();
        AtomicFile cache=new AtomicFile(new File(c.getNoBackupFilesDir(),"server-devices.json"));FileOutputStream out=cache.startWrite();
        try{out.write(new JSONObject().put("devices",rows).put("checked",System.currentTimeMillis()).toString().getBytes(java.nio.charset.StandardCharsets.UTF_8));cache.finishWrite(out);}catch(Exception e){cache.failWrite(out);throw e;}
        if(shareFailed!=null)throw shareFailed;
    }
    /**
     * Phone Library songs whose backup copy is on this server, in Library
     * order, each with its server path. Songs not backed up yet are counted.
     */
    static final class BackedUp { final List<MediaItem> songs=new ArrayList<>();final List<String> paths=new ArrayList<>();int waiting; }
    static BackedUp backedUp(Context c,String server,String library){
        BackedUp out=new BackedUp();
        try{
            JSONObject sources=read(c).getJSONObject("sources");String binding=PlaylistSync.hash(server+"\n"+library);
            for(MediaItem item:LibraryStore.read(c)){
                if(item.localConfiguration==null)continue;Uri uri=item.localConfiguration.uri;
                if(!"content".equals(uri.getScheme())&&!"file".equals(uri.getScheme()))continue;
                if("file".equals(uri.getScheme())&&uri.getPath()!=null&&uri.getPath().startsWith(OfflineStorage.root(c).getPath()+"/"))continue;
                JSONObject known=sources.optJSONObject(PlaylistSync.hash(uri.toString()));
                JSONObject target=known==null||known.optJSONObject("destinations")==null?null:known.getJSONObject("destinations").optJSONObject(binding);
                String path=target==null?"":target.optString("relative_path");
                if(path.isEmpty()){out.waiting++;continue;}
                out.songs.add(item);out.paths.add(path);
            }
        }catch(Exception ignored){}
        return out;
    }
    /** Phone Library originals not yet backed up to this server. */
    static List<MediaItem> notBackedUp(Context c,String server,String library){
        List<MediaItem> out=new ArrayList<>();
        try{
            JSONObject sources=read(c).getJSONObject("sources");String binding=PlaylistSync.hash(server+"\n"+library);
            for(MediaItem item:LibraryStore.read(c)){
                if(item.localConfiguration==null)continue;Uri uri=item.localConfiguration.uri;
                if(!"content".equals(uri.getScheme())&&!"file".equals(uri.getScheme()))continue;
                if("file".equals(uri.getScheme())&&uri.getPath()!=null&&uri.getPath().startsWith(OfflineStorage.root(c).getPath()+"/"))continue;
                JSONObject known=sources.optJSONObject(PlaylistSync.hash(uri.toString()));
                JSONObject target=known==null||known.optJSONObject("destinations")==null?null:known.getJSONObject("destinations").optJSONObject(binding);
                if(target==null||target.optString("relative_path").isEmpty())out.add(item);
            }
        }catch(Exception ignored){}
        return out;
    }
    /** Paired devices' server backups as last synced, or an empty list. */
    /** When the device counts were last fetched from the server, or 0. */
    static long serverDevicesChecked(Context c){try{File f=new File(c.getNoBackupFilesDir(),"server-devices.json");if(!f.isFile())return 0;return new JSONObject(new String(new AtomicFile(f).readFully(),java.nio.charset.StandardCharsets.UTF_8)).optLong("checked");}catch(Exception e){return 0;}}
    static JSONArray serverDevices(Context c){try{File f=new File(c.getNoBackupFilesDir(),"server-devices.json");if(!f.isFile())return new JSONArray();JSONArray rows=new JSONObject(new String(new AtomicFile(f).readFully(),java.nio.charset.StandardCharsets.UTF_8)).optJSONArray("devices");return rows==null?new JSONArray():rows;}catch(Exception e){return new JSONArray();}}
    /** Signs the next request built from {@code headers} (each call replaces the last signature). */
    private static Request.Builder signed(Request.Builder headers,String method,String path){
        for(java.util.Map.Entry<String,String> h:DeviceKey.headers(method,path).entrySet())headers.header(h.getKey(),h.getValue());
        return headers;
    }
}
