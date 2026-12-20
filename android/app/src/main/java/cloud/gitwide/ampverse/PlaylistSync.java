package cloud.gitwide.ampverse;

import android.content.Context;
import android.security.keystore.*;
import android.util.*;
import androidx.media3.common.MediaItem;
import java.io.*;
import java.nio.charset.StandardCharsets;
import java.security.*;
import javax.crypto.*;
import javax.crypto.spec.GCMParameterSpec;
import java.util.*;
import java.util.concurrent.*;
import org.json.*;

/** Change-driven Library synchronization; disconnected work remains durable until an explicit reconnect. */
final class PlaylistSync {
    private static final Object LOCK=new Object();
    private static final PlaylistSyncBoundary PUBLICATION=new PlaylistSyncBoundary();
    private static final ExecutorService WORK=Executors.newSingleThreadExecutor(r->{Thread t=new Thread(r,"amp-playlist-sync");t.setDaemon(true);return t;});
    private static final java.util.Set<Runnable> LISTENERS=new java.util.concurrent.CopyOnWriteArraySet<>();
    private static final LibraryConnectionLifecycle.Startup STARTUP=new LibraryConnectionLifecycle.Startup();private static long selectionGeneration,bindingGeneration;static volatile String status="Choose a Library server to synchronize saved playlists.";
    private enum Phase {CHECKING,WAITING,REVIEW,SYNCED,RETRY,PAUSED,MUSIC_PENDING,SMART_REVIEW,CONNECTING,DISCONNECTED,UNSUPPORTED}
    private static volatile Phase phase=Phase.CHECKING;
    static String summary(Context c){try{if(active(c).isEmpty())return phase==Phase.CHECKING?"Finding Library servers…":phase==Phase.REVIEW?"Choose your Library collection.":"No Library server connected · Saved local playlists kept.";if(!enabled(c))return "Sync paused · Offline music stays available.";}catch(Exception error){return "Open Sync settings to reconnect.";}String result=switch(phase){case CONNECTING->"Connecting to Library updates…";case DISCONNECTED->"Library disconnected · Reconnect to sync.";case UNSUPPORTED->"Server update required · Push sync is unavailable.";case MUSIC_PENDING->"Phone playlists pending · Waiting for missing music backups.";case SMART_REVIEW->"Phone Smart Playlists need source review before sync.";case CHECKING->"Checking playlists…";case WAITING->"Sending saved playlist changes…";case REVIEW->"Some playlist changes need review.";case SYNCED->"Saved playlists cached · Last sync complete.";case RETRY->"Server unavailable · Saved playlists kept.";case PAUSED->"Sync paused · Offline music stays available.";};return result+(PlaylistSyncMusic.status.isEmpty()?"":"\n"+PlaylistSyncMusic.status);}
    static void checkNow(Context c)throws Exception{if(!enabled(c))throw new IOException("Resume playlist sync first");if(subscriptionReady(active(c))){wake(c);return;}phase=Phase.CONNECTING;requestConnection(c,false);changed();}
    private static Phase deliveryPhase(JSONObject state)throws JSONException{boolean queued=false;JSONObject entries=state.getJSONObject("documents");Iterator<String> ids=entries.keys();while(ids.hasNext()){JSONObject entry=entries.getJSONObject(ids.next());if(entry.has("blocked"))return Phase.REVIEW;queued|=entry.has("desired")||entry.has("pending");}return queued?Phase.WAITING:state.optInt("phone_backup_pending")>0?Phase.MUSIC_PENDING:state.optInt("phone_backup_smart_review")>0?Phase.SMART_REVIEW:Phase.SYNCED;}
    static String hash(String s)throws Exception {StringBuilder out=new StringBuilder();for(byte b:MessageDigest.getInstance("SHA-256").digest(s.getBytes(StandardCharsets.UTF_8)))out.append(String.format(Locale.ROOT,"%02x",b&255));return out.toString();}
    private static File folder(Context c){return new File(c.getNoBackupFilesDir(),"playlist-sync");}
    private static String active(Context c){try{JSONObject selected=ServerConnections.get(c).registry.selected("library");return selected==null?"":hash(selected.getString("id")+"\n"+selected.getString("library_id"));}catch(Exception error){android.util.Log.w("AMPServers","Saved Library selection unavailable",error);return "";}}
    private static File file(Context c,String key,String suffix){if(!key.matches("[0-9a-f]{64}"))throw new IllegalArgumentException("Invalid saved server binding");return new File(folder(c),key+suffix);}
    static JSONObject read(Context c,String key)throws Exception {File f=file(c,key,".json");try(InputStream in=new AtomicFile(f).openRead()){ByteArrayOutputStream out=new ByteArrayOutputStream();byte[] b=new byte[8192];int n;while((n=in.read(b))!=-1){if(out.size()+n>16*1024*1024)throw new IOException("Saved sync state too large");out.write(b,0,n);}JSONObject state=new JSONObject(out.toString(StandardCharsets.UTF_8.name()));if(state.optInt("version")!=1)throw new IOException("Unsupported saved playlist sync state");return state;}}
    private static void write(Context c,String key,JSONObject state)throws Exception {if(!folder(c).isDirectory()&&!folder(c).mkdirs())throw new IOException("Cannot create private sync folder");byte[] bytes=state.toString().getBytes(StandardCharsets.UTF_8);if(bytes.length>16*1024*1024)throw new IOException("Sync state limit reached; drafts retained");AtomicFile f=new AtomicFile(file(c,key,".json"));FileOutputStream out=f.startWrite();try{out.write(bytes);out.getFD().sync();f.finishWrite(out);}catch(Exception e){f.failWrite(out);throw e;}}
    private static SecretKey secretKey()throws Exception {KeyStore store=KeyStore.getInstance("AndroidKeyStore");store.load(null);String alias="amp-playlist-sync-v1";if(store.containsAlias(alias))return (SecretKey)store.getKey(alias,null);KeyGenerator gen=KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES,"AndroidKeyStore");gen.init(new KeyGenParameterSpec.Builder(alias,KeyProperties.PURPOSE_ENCRYPT|KeyProperties.PURPOSE_DECRYPT).setBlockModes(KeyProperties.BLOCK_MODE_GCM).setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE).build());return gen.generateKey();}
    private static void credential(Context c,String key,JSONObject value)throws Exception {Cipher cipher=Cipher.getInstance("AES/GCM/NoPadding");cipher.init(Cipher.ENCRYPT_MODE,secretKey());cipher.updateAAD(key.getBytes(StandardCharsets.UTF_8));JSONObject sealed=new JSONObject().put("iv",android.util.Base64.encodeToString(cipher.getIV(),android.util.Base64.NO_WRAP)).put("ciphertext",android.util.Base64.encodeToString(cipher.doFinal(value.toString().getBytes(StandardCharsets.UTF_8)),android.util.Base64.NO_WRAP));AtomicFile f=new AtomicFile(file(c,key,".credential"));FileOutputStream out=f.startWrite();try{out.write(sealed.toString().getBytes(StandardCharsets.UTF_8));out.getFD().sync();f.finishWrite(out);}catch(Exception e){f.failWrite(out);throw e;}}
    private static JSONObject credential(Context c,String key)throws Exception {byte[] bytes;try(InputStream in=new AtomicFile(file(c,key,".credential")).openRead()){ByteArrayOutputStream out=new ByteArrayOutputStream();byte[] b=new byte[1024];int n;while((n=in.read(b))!=-1){if(out.size()+n>16384)throw new IOException("Credential record invalid");out.write(b,0,n);}bytes=out.toByteArray();}JSONObject sealed=new JSONObject(new String(bytes,StandardCharsets.UTF_8));Cipher cipher=Cipher.getInstance("AES/GCM/NoPadding");cipher.init(Cipher.DECRYPT_MODE,secretKey(),new GCMParameterSpec(128,android.util.Base64.decode(sealed.getString("iv"),android.util.Base64.NO_WRAP)));cipher.updateAAD(key.getBytes(StandardCharsets.UTF_8));return new JSONObject(new String(cipher.doFinal(android.util.Base64.decode(sealed.getString("ciphertext"),android.util.Base64.NO_WRAP)),StandardCharsets.UTF_8));}
    static JSONObject playlistServiceAccess(Context c)throws Exception {String key=hash("playlist-service-access");try{return credential(c,key);}catch(FileNotFoundException absent){return new JSONObject();}}
    static void playlistServiceAccess(Context c,JSONObject access)throws Exception {if(!folder(c).isDirectory()&&!folder(c).mkdirs())throw new IOException("Cannot save playlist-service access");credential(c,hash("playlist-service-access"),access);}
    static void serverCredential(Context c,String id,String password)throws Exception{
        if(!folder(c).isDirectory()&&!folder(c).mkdirs())throw new IOException("Cannot save server access");
        credential(c,hash("server-registry\n"+id),new JSONObject().put("password",password));
    }
    static String serverCredential(Context c,String id)throws Exception{
        String key=hash("server-registry\n"+id);
        if(!file(c,key,".credential").exists())return "";
        return credential(c,key).getString("password");
    }
    static void forgetServerCredential(Context c,String id)throws Exception{new AtomicFile(file(c,hash("server-registry\n"+id),".credential")).delete();}
    private static volatile LibraryEventStream push;
    private static volatile String pushKey="";
    private static final LibraryConnectionLifecycle.Requests CONNECTIONS=new LibraryConnectionLifecycle.Requests();
    private static final java.util.concurrent.atomic.AtomicBoolean cycleQueued=new java.util.concurrent.atomic.AtomicBoolean();
    static JSONObject analysisStamp(JSONObject list) {
        synchronized (LOCK) {
            return push != null && pushKey.equals(list.optString("_sync_binding")) ? push.analysisStamp() : null;
        }
    }
    private static boolean subscriptionReady(String key){LibraryEventStream source=push;return key.equals(pushKey)&&source!=null&&source.ready();}
    static String connectionLabel(Context c){try{if(!hasBinding(c))return "No server";if(!enabled(c))return "Paused";}catch(Exception error){return "Disconnected";}return subscriptionReady(active(c))?"Connected":phase==Phase.CONNECTING?"Connecting":phase==Phase.UNSUPPORTED?"Update server":"Disconnected";}
    static boolean connectedTo(String key) { return !key.isEmpty() && subscriptionReady(key); }
    private static void closePush(){LibraryEventStream previous=push;push=null;pushKey="";LibraryOffline.stopAutomaticUpdates();PeerControlTrust.clear();if(previous!=null)previous.close();}
    static void start(Context context){
        Context c=context.getApplicationContext();if(!STARTUP.begin())return;
        android.net.ConnectivityManager network=c.getSystemService(android.net.ConnectivityManager.class);
        if(network!=null){LibraryConnectionLifecycle.Networks<android.net.Network> networks=new LibraryConnectionLifecycle.Networks<>(network.getActiveNetwork());
            network.registerDefaultNetworkCallback(new android.net.ConnectivityManager.NetworkCallback(){
                @Override public void onAvailable(android.net.Network available){if(networks.available(available))requestConnection(c,true);}
                @Override public void onCapabilitiesChanged(android.net.Network changed, android.net.NetworkCapabilities caps) {
                    if (changed.equals(network.getActiveNetwork()) && LibraryOffline.wifiUpdates(c)
                            && LibraryOffline.wifi(c) == null) LibraryOffline.stopAutomaticUpdates();
                }
                @Override public void onLost(android.net.Network lost){if(!networks.lost(lost))return;WORK.execute(()->{closePush();try{ServerConnections.get(c).offline();}catch(Exception failure){android.util.Log.w("AMPServers","Server status unavailable",failure);}phase=Phase.DISCONNECTED;status="Library network disconnected. Saved data and current audio were kept.";PlaylistSyncMusic.cancel();changed();});}
            });
        }
        requestConnection(c,false);
    }
    static void onForeground(Context c){start(c);try{ServerConnections.get(c).reconnectOffline();}catch(Exception error){android.util.Log.w("AMPServers","Could not resume saved connections",error);}registryChanged(c);}
    static void registryChanged(Context context){Context c=context.getApplicationContext();WORK.execute(()->{try{JSONObject saved=ServerConnections.get(c).registry.selected("library");if(phase==Phase.DISCONNECTED&&saved!=null&&"online".equals(saved.optString("status"))&&enabled(c))requestConnection(c,false);}catch(Exception error){android.util.Log.w("AMPServers","Saved Library could not reconnect",error);}});}
    static void refreshIfConnected(Context context) {
        // Reconnect already reads all local playlists. An edit alone must not start discovery.
        String key = pushKey;
        if (!key.isEmpty() && subscriptionReady(key)) queueCycle(context.getApplicationContext());
    }
    static void wake(Context context) {
        Context c = context.getApplicationContext();
        start(c);
        queueCycle(c);
    }
    private static void queueCycle(Context c) {
        if (!cycleQueued.compareAndSet(false, true)) return;
        WORK.execute(() -> {
            cycleQueued.set(false);
            cycle(c);
        });
    }
    private static void requestConnection(Context context,boolean networkEdge){
        Context c=context.getApplicationContext();if(!CONNECTIONS.request(networkEdge))return;
        WORK.execute(()->{
            Boolean requested;
            while((requested=CONNECTIONS.next())!=null){
                try{connectPush(c,requested);}
                catch(Exception error){closePush();phase=Phase.DISCONNECTED;status=error.getMessage()==null?"Library connection failed. Reconnect explicitly.":error.getMessage();changed();}
            }
        });
    }
    private static void connectPush(Context c,boolean networkEdge)throws Exception{
        String key=active(c);
        if(key.isEmpty()){
            if(c.getSharedPreferences("server-registry",0).getBoolean("initial-selection-disabled",false)){phase=Phase.REVIEW;status="Choose a saved Library server to resume sync.";changed();return;}
            List<LibraryDiscovery.Host> hosts=LibraryDiscovery.find();for(LibraryDiscovery.Host host:hosts)ServerConnections.get(c).remember(host);LibraryDiscovery.Host automatic=LibraryDiscovery.automatic(hosts);
            if(automatic!=null){enableInitial(c,automatic);}else{phase=hosts.isEmpty()?Phase.DISCONNECTED:Phase.REVIEW;status=hosts.isEmpty()?"No Library server discovered. Choose Library servers to connect.":"Choose your Library collection.";changed();}return;
        }
        JSONObject state,access;long generation;
        synchronized(LOCK){state=read(c,key);if(!selected(c,key,state)){closePush();return;}if(!networkEdge&&key.equals(pushKey)&&push!=null&&push.active())return;access=credential(c,key);generation=bindingGeneration;}
        phase=Phase.CONNECTING;changed();
        LibraryDiscovery.Host verified;
        if(networkEdge){verified=null;for(LibraryDiscovery.Host candidate:LibraryDiscovery.find())if(candidate.matches(state.getString("server_id"),state.getString("library_id"))){verified=candidate;break;}if(verified==null)throw new IOException("The paired Library was not discovered on this network. Reconnect Library explicitly.");}
        else verified=LibraryDiscovery.paired(ServerConnections.get(c).registry.selected("library").getString("base"),state.getString("server_id"),state.getString("library_id"),LibraryDiscovery::probe);
        if(!verified.matches(state.getString("server_id"),state.getString("library_id")))throw new IOException("Selected Library identity changed. No saved password was sent.");
        ServerConnections.get(c).remember(verified);
        final String boundServer=verified.server;
        final LibraryEventStream[] source=new LibraryEventStream[1];
        source[0]=new LibraryEventStream(verified.base,access.getString("password"),verified.server,verified.library,new LibraryEventStream.Listener(){
            public void ready(JSONObject event){WORK.execute(()->{if(push!=source[0])return;phase=Phase.CHECKING;status="Connected. Syncing saved playlists.";cycle(c);});}
            public void changed(JSONObject event,boolean definitions){if(push!=source[0])return;if(definitions)wake(c);else PlaylistSync.changed();}
            public void disconnected(String message,boolean unsupported){WORK.execute(()->{if(push!=source[0])return;PeerControlTrust.clear();phase=unsupported?Phase.UNSUPPORTED:Phase.DISCONNECTED;status=message;try{ServerConnections.get(c).registry.state(boundServer,"offline");}catch(Exception invalid){android.util.Log.w("AMPServers","Could not share Library status",invalid);}PlaylistSyncMusic.cancel();PlaylistSync.changed();});}
        });
        synchronized(LOCK){if(generation!=bindingGeneration||!key.equals(active(c))||!selected(c,key,read(c,key))){source[0].close();return;}closePush();access.put("base",verified.base);credential(c,key,access);state.put("base",verified.base).put("server_name",verified.name);write(c,key,state);c.getSharedPreferences("playlist-sync-selection",0).edit().putString("name",verified.name).apply();pushKey=key;push=source[0];}
        source[0].start();
    }
    static void listen(Runnable listener){LISTENERS.add(listener);}static void unlisten(Runnable listener){LISTENERS.remove(listener);}
    private static void changed(){new android.os.Handler(android.os.Looper.getMainLooper()).post(()->{for(Runnable r:LISTENERS)r.run();});}
    static boolean hasBinding(Context c){return !active(c).isEmpty();}
    static void enable(Context context,String base,String password,String expectedServer,String expectedLibrary)throws Exception {enable(context,base,password,expectedServer,expectedLibrary,false);}
    static void enableInitial(Context context,LibraryDiscovery.Host host)throws Exception {if(!host.passwordRequired)enable(context,host.base,"",host.server,host.library,true);}
    private static void enable(Context context,String base,String password,String expectedServer,String expectedLibrary,boolean initialOnly)throws Exception {
        Context c=context.getApplicationContext();
        LibraryDiscovery.Host verified=LibraryDiscovery.probe(base);String normalized=verified.base;
        if(!verified.matches(expectedServer,expectedLibrary))throw new IOException("Selected library identity changed; choose the server again");
        // The management password protects edits. Use the phone identity for the first
        // read as well as later refreshes, so shared playlists have the same viewer.
        DeviceKey.init(c);
        if (verified.capabilities.optInt("device_pairing") > 0)
            DeviceKey.ensurePaired(c, normalized, verified.server);
        String server=verified.server,library=verified.library;
        PlaylistSyncHttp http=new PlaylistSyncHttp(normalized,password,server,library);JSONObject snapshot=http.snapshot();String key=hash(server+"\n"+library);
        boolean committed=PUBLICATION.select(()->{synchronized(LOCK){if(initialOnly&&!active(c).isEmpty())return false;File stored=file(c,key,".json");boolean evidence=stored.exists()||new File(stored.getPath()+".bak").exists()||new File(stored.getPath()+".new").exists();JSONObject state=evidence?read(c,key):PlaylistSyncModel.state(server,library,DeviceKey.id(c));PlaylistSyncModel.pull(state,snapshot);state.put("base",normalized).put("server_name",verified.name).put("enabled",true);selectionGeneration++;bindingGeneration++;write(c,key,state);credential(c,key,new JSONObject().put("base",normalized).put("password",password).put("server_id",server).put("library_id",library));ServerConnections connections=ServerConnections.get(c);connections.remember(verified);connections.registry.select("library",server);if(!c.getSharedPreferences("server-registry",0).edit().putBoolean("initial-selection-disabled",false).commit())throw new IOException("Could not save Library selection");}return true;});
        if(!committed)return;closePush();phase=Phase.CONNECTING;status="Library sync enabled. Connecting…";requestConnection(c,false);changed();
    }
    static boolean reconnectPaired(Context context,LibraryDiscovery.Host host)throws Exception {
        Context c=context.getApplicationContext();String password;
        synchronized(LOCK){String key=active(c);if(key.isEmpty()||!key.equals(hash(host.server+"\n"+host.library)))return false;JSONObject state=read(c,key);if(!host.matches(state.getString("server_id"),state.getString("library_id")))return false;password=credential(c,key).getString("password");}
        enable(c,host.base,password,host.server,host.library);return true;
    }
    static String selectedName(Context c){try{JSONObject selected=ServerConnections.get(c).registry.selected("library");return selected==null?"Library server":ServerRegistry.label(selected);}catch(Exception unavailable){return "Library server";}}
    static void musicChanged(){changed();}
    static void pause(Context c)throws Exception {closePush();PlaylistSyncMusic.cancel();synchronized(LOCK){String key=active(c);JSONObject state=read(c,key);state.put("enabled",false);selectionGeneration++;write(c,key,state);}phase=Phase.PAUSED;status="Playlist sync paused; phone drafts retained.";changed();}
    static void resume(Context c)throws Exception {synchronized(LOCK){String key=active(c);if(key.isEmpty())throw new IOException("Choose a server first");JSONObject state=read(c,key);credential(c,key);state.put("enabled",true);selectionGeneration++;write(c,key,state);}phase=Phase.CONNECTING;status="Connecting to your Library…";requestConnection(c,false);changed();}
    private static boolean selected(Context c,String key,JSONObject state) {
        return PlaylistSyncBoundary.selected(active(c),key,state.optBoolean("enabled"));
    }
    private static PlaylistSyncSmart.Inventory phoneSources(Context c,JSONArray local)throws JSONException {
        Map<String,MediaItem> songs=new LinkedHashMap<>();for(MediaItem item:LibraryStore.read(c))songs.put(item.mediaId,item);
        Map<String,String> folders=new HashMap<>();android.content.SharedPreferences paths=c.getSharedPreferences("phone-folders",0);
        for(String id:songs.keySet())folders.put(id,paths.getString(id,"").replace((char)92,'/'));
        return PlaylistSyncSmart.build(local,new ArrayList<>(songs.keySet()),folders,(id,list)->PhoneSmartRules.matches(c,songs.get(id),list));
    }
    private static boolean deliveryCurrent(Context c,String key,JSONObject state){return selected(c,key,state)&&subscriptionReady(key);}
    private static void cycle(Context c){
        String key=active(c);
        if(key.isEmpty()||!subscriptionReady(key))return;
        try{
            JSONObject state,sealed;long authorityGeneration;
            synchronized(LOCK){state=read(c,key);if(!deliveryCurrent(c,key,state))return;sealed=credential(c,key);authorityGeneration=selectionGeneration;}
            // Public identity verification precedes every use of the saved access code.
            LibraryDiscovery.Host verified=LibraryDiscovery.probe(sealed.getString("base"));
            if(!verified.matches(state.getString("server_id"),state.getString("library_id")))throw new IOException("Library identity changed. Reconnect explicitly.");
            synchronized(LOCK){state=read(c,key);if(authorityGeneration!=selectionGeneration||!deliveryCurrent(c,key,state)||!verified.matches(state.getString("server_id"),state.getString("library_id")))return;
                boolean sourceChanged=!verified.base.equals(sealed.getString("base"))||!verified.name.equals(state.optString("server_name"));
                if(!verified.base.equals(sealed.getString("base"))){sealed.put("base",verified.base);credential(c,key,sealed);}
                if(sourceChanged){state.put("base",verified.base).put("server_name",verified.name);write(c,key,state);}
                c.getSharedPreferences("playlist-sync-selection",0).edit().putString("name",verified.name).apply();
            }
            // Paired phones sync their own playlists without the server password.
            boolean hasPair=verified.capabilities!=null&&verified.capabilities.optInt("device_pairing")>0&&DeviceKey.ensurePaired(c,sealed.getString("base"),state.getString("server_id"));
            if(hasPair)
                synchronized(LOCK){state=read(c,key);String device=DeviceKey.id(c);if(!device.equals(state.optString("device_id"))){state.put("device_id",device);write(c,key,state);}}
            PlaylistSyncHttp http=new PlaylistSyncHttp(sealed.getString("base"),sealed.getString("password"),state.getString("server_id"),state.getString("library_id"));
            JSONObject snapshot=http.snapshot();
            if(hasPair&&verified.capabilities.optInt("signed_device_roster")>0){
                PeerControlTrust.refresh(c,http.base,http.server,http.library,()->key.equals(active(c))&&subscriptionReady(key));
            }
            JSONArray sharingRequests=null;
            if(snapshot.optBoolean("playlist_access"))try{
                PlaylistSyncHttp paired=new PlaylistSyncHttp(http.base,"",http.server,http.library);
                PlaylistSyncHttp.Reply reply=paired.request("/api/requests",null);
                if(reply.code==200)sharingRequests=reply.body.optJSONArray("requests");
            }catch(Exception ignored){/* Keep the last request status while syncing playlists. */}
            JSONArray phoneLists=PhonePlaylists.local(c);
            PlaylistSyncSmart.Inventory phoneSources=phoneSources(c,phoneLists);
            JSONArray previousRequests=null;
            synchronized(LOCK){
                state=read(c,key);if(!deliveryCurrent(c,key,state))return;PlaylistSyncModel.pull(state,snapshot);
                if(sharingRequests!=null){
                    previousRequests=state.optJSONArray("playlist_share_requests");
                    state.put("playlist_share_requests",sharingRequests);
                }
                android.content.SharedPreferences phone=c.getSharedPreferences("phone-music-sync",0);String owner=phone.getString("owner","");
                if(owner.isEmpty()){owner=UUID.randomUUID().toString();if(!phone.edit().putString("owner",owner).commit())throw new IOException("Cannot save phone sync identity");}
                PlaylistSyncAuto.Result copies=PlaylistSyncAuto.queue(state,phoneLists,owner,phoneSources);
                state.put("phone_backup_pending",copies.pending).put("phone_backup_smart_review",copies.smart);
                write(c,key,state);
            }
            if(sharingRequests!=null)PlaylistSharingUi.notifyIncoming(c,state.optString("device_id"),previousRequests,sharingRequests);
            // Pause/selection are checked again before assigning a durable pending operation.
            JSONObject operation;
            synchronized(LOCK){state=read(c,key);if(!deliveryCurrent(c,key,state))return;operation=PlaylistSyncModel.next(state);if(operation!=null)write(c,key,state);}
            if(operation!=null){
                PlaylistSyncHttp.Reply reply=PUBLICATION.dispatch(()->{
                    synchronized(LOCK){JSONObject latest=read(c,key);JSONObject entry=latest.getJSONObject("documents").optJSONObject(operation.getString("document_id"));JSONObject pending=entry==null?null:entry.optJSONObject("pending");
                        return deliveryCurrent(c,key,latest)&&pending!=null&&operation.getString("operation_id").equals(pending.optString("operation_id"));
                    }
                },()->http.request("/api/sync/v1/playlist-operations",operation));
                if(reply==null)return; // Old authority outbox is retained without publication.
                synchronized(LOCK){state=read(c,key);PlaylistSyncModel.reply(state,operation,reply.code,reply.body);if(reply.code==200&&"applied".equals(reply.body.optString("status")))PlaylistSyncAuto.acknowledged(state,reply.body);write(c,key,state);}
                if(reply.code==401||reply.code==403&&!"playlist_not_yours".equals(reply.body.optString("code")))throw new IOException("Access code rejected; saved edits retained");
                if(reply.code==200&&"applied".equals(reply.body.optString("status")))wake(c);
            }
            // Only acknowledged server documents retire downloaded playlist copies.
            JSONObject offlineState;synchronized(LOCK){offlineState=PlaylistSyncModel.copy(read(c,key));}
            LibraryOffline.synchronize(c,key,offlineState);
            LibraryOffline.refreshDownloads(c, key);
            removeDeletedCopies(c,key);
            // Server references are learned from canonical documents, explicit search and verified content receipts. No whole-catalog refresh loop.
            final JSONObject musicCapture; final JSONObject musicAccess=sealed;
            synchronized(LOCK){if(authorityGeneration!=selectionGeneration||!deliveryCurrent(c,key,read(c,key)))return;musicCapture=PlaylistSyncModel.copy(read(c,key)).put("_publication_generation",authorityGeneration);}
            PlaylistSyncMusic.wake(c,musicAccess,()->{synchronized(LOCK){return selectionGeneration==musicCapture.optLong("_publication_generation",-1)&&key.equals(active(c))&&subscriptionReady(key);}},(path,mediaId,title)->{
                JSONArray waitingDocs;
                synchronized(LOCK){
                    if(!subscriptionReady(key)||!searchCurrent(c,musicCapture))throw new IOException("Selected server changed; backup mapping retained for retry");
                    JSONObject latest=read(c,key);String trackKey=PlaylistSyncModel.trackKey(path);
                    latest.getJSONObject("catalog").put(trackKey,new JSONObject().put("library_id",musicCapture.getString("library_id")).put("relative_path",path).put("track_key",trackKey).put("title",title));
                    latest.getJSONObject("mappings").put(trackKey,mediaId);
                    JSONObject phoneRefs=latest.optJSONObject("phone_music_refs");if(phoneRefs==null){phoneRefs=new JSONObject();latest.put("phone_music_refs",phoneRefs);}phoneRefs.put(mediaId,trackKey);
                    JSONObject pendingAdds=latest.optJSONObject("pending_phone_adds");waitingDocs=pendingAdds==null?null:(JSONArray)pendingAdds.remove(mediaId);
                    write(c,key,latest);
                }
                // Playlists this song was added to before its backup reached the server.
                if(waitingDocs!=null)addBackedUp(c,key,waitingDocs,new JSONObject().put("library_id",musicCapture.getString("library_id")).put("track_key",PlaylistSyncModel.trackKey(path)).put("relative_path",path));
                changed();wake(c);
            });

            synchronized(LOCK){if(!deliveryCurrent(c,key,read(c,key)))return;}
            synchronized(LOCK){JSONObject latest=read(c,key);status=PlaylistSyncModel.deliveryStatus(latest);phase=deliveryPhase(latest);}changed();
        }catch(Exception e){
            if(!active(c).equals(key))return;
            closePush();phase=Phase.DISCONNECTED;status="Library sync disconnected: "+(e.getMessage()==null?"connection unavailable":e.getMessage());changed();
        }
    }
    /** Makes an editable copy of another device's playlist, owned by this phone. */
    static String copyToMine(Context c,JSONObject list)throws Exception{
        String key=list.getString("_sync_binding");
        synchronized(LOCK){JSONObject s=read(c,key);if(!selected(c,key,s))throw new IOException("Turn on playlist sync with this server first");
            JSONObject visible=current(c,list).getJSONObject("_sync_envelope");
            String from=visible.optString("owner_name","").trim();
            if(from.isEmpty()||visible.isNull("owner_name"))from="another device";
            boolean smart="smart".equals(visible.getString("kind"));String id=UUID.randomUUID().toString();
            JSONObject d=PlaylistSyncModel.copy(visible.getJSONObject("document"));String name=d.optString("name")+" (copied from "+from+")";d.put("name",name);if(smart)d.put("id",id);
            JSONObject envelope=new JSONObject().put("document_id",(smart?"smart_":"normal_")+id).put("kind",smart?"smart":"normal").put("document_version",smart?Math.max(2,PhoneSmartRules.requiredVersion(d)):1).put("new_document",true).put("revision",smart?s.opt("smart_revision"):JSONObject.NULL).put("document",d);
            PlaylistSyncModel.save(s,envelope,d);write(c,key,s);
            changed();wake(c);return name;}
    }
    /** Deletes a synced playlist from the server and every device. Songs stay in the library. */
    static void deleteFromServer(Context c,JSONObject list)throws Exception{
        String key=list.getString("_sync_binding");String id=list.getJSONObject("_sync_envelope").getString("document_id");
        synchronized(LOCK){requireEditable(c,current(c,list));JSONObject state=read(c,key);PlaylistSyncModel.requestDelete(state,id);write(c,key,state);}
        changed();wake(c);
    }
    /** Removes phone downloads of playlists that are gone from the server. */
    private static void removeDeletedCopies(Context c,String key){
        JSONArray ids;synchronized(LOCK){try{JSONObject state=read(c,key);ids=state.optJSONArray("removed_documents");if(ids==null||ids.length()==0)return;state.remove("removed_documents");write(c,key,state);}catch(Exception e){return;}}
        for(int i=0;i<ids.length();i++){String id=ids.optString(i);
            try{LibraryOffline.remove(c,new JSONObject().put("_sync_binding",key).put("_sync_envelope",new JSONObject().put("document_id",id)));}
            catch(Exception e){android.util.Log.w("AMPSync","Kept the download of a deleted playlist",e);}
        }
        changed();
    }
    static JSONArray lists(Context c){return lists(c,active(c));}
    static JSONArray pairedDevices(Context c) {
        synchronized (LOCK) {
            String key = active(c);
            if (!key.isEmpty()) try {
                JSONArray devices = read(c,key).optJSONArray("paired_devices");
                if (devices != null) return devices;
            } catch (Exception error) {
                android.util.Log.w("AMPPlaylists","Could not read saved device names",error);
            }
            return new JSONArray();
        }
    }
    static void addUnlistedCards(Context c, JSONArray cards) throws Exception {
        synchronized(LOCK){
            String key=active(c);
            if(key.isEmpty())return;
            JSONObject state=read(c,key);
            JSONArray names=state.optJSONArray("locked_playlists"),requests=state.optJSONArray("playlist_share_requests");
            if(names==null)return;
            Set<String> pending=new HashSet<>();
            if(requests!=null)for(int i=0;i<requests.length();i++){
                JSONObject row=requests.optJSONObject(i);
                if(row!=null&&row.isNull("accepted")&&state.optString("device_id").equals(row.optString("from")))
                    pending.add(row.optString("document_id"));
            }
            for(int i=0;i<names.length();i++){
                JSONObject row=names.getJSONObject(i);
                cards.put(new JSONObject().put("name",row.getString("name")).put("_unlisted",true)
                    .put("_request_pending",pending.contains(row.getString("document_id")))
                    .put("_sync_binding",key)
                    .put("_sync_envelope",PlaylistSyncModel.copy(row)));
            }
        }
    }
    static JSONArray lists(Context c,String key){JSONArray out=new JSONArray();if(key.isEmpty())return out;try{synchronized(LOCK){JSONObject state=read(c,key),entries=state.getJSONObject("documents");Iterator<String> ids=entries.keys();while(ids.hasNext()){String id=ids.next();JSONObject e=entries.getJSONObject(id);if(!e.has("baseline")&&!e.has("desired")||e.optBoolean("delete")||e.optBoolean("hidden_by_server"))continue;out.put(projectRow(state,key,id,e));}}}catch(Exception e){status="Saved server playlists unavailable; retained state was not replaced.";}return out;}
    private static JSONObject projectRow(JSONObject state,String key,String id,JSONObject e)throws JSONException {
        JSONObject v=PlaylistSyncModel.visible(e);JSONObject row=v.getString("kind").equals("smart")?PlaylistSyncModel.copy(v.getJSONObject("document")):new JSONObject();if(v.getString("kind").equals("smart")){row.put("energy",row.isNull("target_energy")?-1:(row.optDouble("target_energy",5.5)-1)/9);JSONObject plan=row.optJSONObject("energy_progression");if(plan!=null)plan.put("target",(plan.optDouble("target",7.3)-1)/9);for(String field:new String[]{"excluded","preferred"}){JSONArray normalized=new JSONArray(),refs=row.optJSONArray(field);if(refs!=null)for(int r=0;r<refs.length();r++){String mapped=state.getJSONObject("mappings").optString(refs.getString(r));if(!mapped.isEmpty())normalized.put(mapped);}row.put(field,normalized);}String recognition=state.getJSONObject("mappings").optString(row.optString("recognition_song"));row.put("recognition_song",recognition);}return row.put("id","server-"+key.substring(0,12)+"-"+id).put("name",v.getJSONObject("document").optString("name",id)).put("smart",v.getString("kind").equals("smart")).put("_sync_binding",key).put("_sync_envelope",v).put("_sync_blocked",e.has("blocked")).put("_sync_review",PlaylistSyncModel.canReview(e)).put("_sync_pending",e.has("desired")||e.has("pending"));
    }
    static final class PlaylistMissingException extends IOException {PlaylistMissingException(){super("This playlist is no longer saved; reopen Library");}}
    static JSONObject current(Context c,JSONObject list)throws Exception {
        synchronized(LOCK){String key=list.getString("_sync_binding"),id=list.getJSONObject("_sync_envelope").getString("document_id");JSONObject state=read(c,key),entry=state.getJSONObject("documents").optJSONObject(id);
            if(entry==null||!entry.has("baseline")&&!entry.has("desired")||entry.optBoolean("delete")||entry.optBoolean("hidden_by_server"))throw new PlaylistMissingException();
            // The UI may use a local-draft alias; binding and document ID own the saved identity.
            return projectRow(state,key,id,entry);}
    }
    static boolean ownedByAnotherDevice(Context c,JSONObject list) {
        JSONObject envelope=list.optJSONObject("_sync_envelope");
        if(envelope==null||envelope.isNull("owner_device"))return false;
        String owner=envelope.optString("owner_device");
        return !owner.isEmpty()&&!owner.equals(DeviceKey.id(c));
    }
    static void requireEditable(Context c,JSONObject list)throws IOException {
        if(ownedByAnotherDevice(c,list))throw new IOException("Use Copy to my playlists to make changes.");
    }
    static void saved(Context c,JSONObject list,JSONObject document)throws Exception {String key=list.getString("_sync_binding");synchronized(LOCK){requireEditable(c,current(c,list));JSONObject state=read(c,key);PlaylistSyncModel.save(state,list.getJSONObject("_sync_envelope"),document);write(c,key,state);}phase=Phase.WAITING;status="Saved phone edit queued; waiting for server acknowledgment.";wake(c);changed();}
    /** The saved server access (base, password, server and library ids) for a synced playlist. */
    static JSONObject access(Context c,JSONObject list)throws Exception {synchronized(LOCK){return credential(c,list.getString("_sync_binding"));}}
    static JSONObject stateFor(Context c,JSONObject list)throws Exception {synchronized(LOCK){return read(c,list.getString("_sync_binding")).put("_publication_generation",selectionGeneration).put("_asset_generation",bindingGeneration);}}
    /**
     * A phone song backed up to this server, as a playlist reference. The
     * entry plays the phone's own file here and the server copy elsewhere.
     */
    /** Adds a phone song to a server playlist as soon as its backup is on the server; it backs up first. */
    static void addWhenBackedUp(Context c,JSONObject list,String mediaId)throws Exception {
        String key=list.getString("_sync_binding"),doc=list.getJSONObject("_sync_envelope").getString("document_id");
        synchronized(LOCK){requireEditable(c,current(c,list));JSONObject s=read(c,key);
            JSONObject pending=s.optJSONObject("pending_phone_adds");if(pending==null){pending=new JSONObject();s.put("pending_phone_adds",pending);}
            JSONArray docs=pending.optJSONArray(mediaId);if(docs==null){docs=new JSONArray();pending.put(mediaId,docs);}
            boolean known=false;for(int i=0;i<docs.length();i++)known|=doc.equals(docs.optString(i));if(!known)docs.put(doc);
            write(c,key,s);}
        PlaylistSyncMusic.backUpFirst(c,mediaId);wake(c);
    }
    /** How many phone songs are waiting for backup before joining this playlist. */
    static int waitingToJoin(Context c,JSONObject list){try{String doc=list.getJSONObject("_sync_envelope").getString("document_id");JSONObject pending;synchronized(LOCK){pending=read(c,list.getString("_sync_binding")).optJSONObject("pending_phone_adds");}
        if(pending==null)return 0;int n=0;Iterator<String> ids=pending.keys();while(ids.hasNext()){JSONArray docs=pending.optJSONArray(ids.next());for(int i=0;docs!=null&&i<docs.length();i++)if(doc.equals(docs.optString(i)))n++;}return n;}catch(Exception e){return 0;}}
    private static void addBackedUp(Context c,String key,JSONArray docs,JSONObject reference){
        JSONArray all=lists(c,key);
        for(int d=0;d<docs.length();d++){String doc=docs.optString(d);
            for(int i=0;i<all.length();i++){JSONObject list=all.optJSONObject(i);
                try{if(list==null||!doc.equals(list.getJSONObject("_sync_envelope").getString("document_id")))continue;
                    JSONObject document=PlaylistSyncModel.copy(list.getJSONObject("_sync_envelope").getJSONObject("document"));
                    document.getJSONArray("tracks").put(PlaylistSyncModel.copy(reference));saved(c,list,document);
                }catch(Exception skipped){android.util.Log.w("AMPPlaylistSync","Backed-up song not added to playlist: "+skipped.getMessage());}
            }}
    }
    static JSONObject phoneSongReference(Context c,JSONObject list,String path,MediaItem song)throws Exception {
        String key=list.getString("_sync_binding");
        synchronized(LOCK){
            JSONObject s=read(c,key);String library=s.getString("library_id"),track=PlaylistSyncModel.trackKey(path);
            JSONObject entry=new JSONObject().put("library_id",library).put("relative_path",path);
            if(song.mediaMetadata.title!=null)entry.put("title",song.mediaMetadata.title.toString());
            if(song.mediaMetadata.artist!=null)entry.put("artist",song.mediaMetadata.artist.toString());
            s.getJSONObject("catalog").put(track,entry);s.getJSONObject("mappings").put(track,song.mediaId);write(c,key,s);
            return new JSONObject().put("library_id",library).put("track_key",track).put("relative_path",path);
        }
    }
    static void map(Context c,JSONObject list,String track,String mediaId)throws Exception {String key=list.getString("_sync_binding");synchronized(LOCK){JSONObject s=read(c,key);s.getJSONObject("mappings").put(track,mediaId);write(c,key,s);}changed();}
    static List<MediaItem> media(Context c){List<MediaItem> all=new ArrayList<>(LibraryStore.read(c));all.addAll(RadioOffline.all(c));return all;}
    static List<MediaItem> items(Context c,JSONObject list)throws Exception {
        JSONObject s=stateFor(c,list),v=list.getJSONObject("_sync_envelope"),maps=s.getJSONObject("mappings");Map<String,MediaItem> media=new LinkedHashMap<>();for(MediaItem m:media(c))media.put(m.mediaId,PlaybackLoudness.withTarget(m,PlaybackLoudness.config(s.optJSONObject("playback"))));List<MediaItem> out=new ArrayList<>();
        if(v.getString("kind").equals("normal")){
            // Mapped entries play their file; others play the phone's song with the same name.
            JSONObject names=v.getJSONObject("document").optJSONObject("_amp_names");
            Map<String,MediaItem> byName=names==null?null:PlaylistNames.index(media.values(),m->new String[]{m.mediaMetadata.artist==null?"":m.mediaMetadata.artist.toString(),m.mediaMetadata.title==null?"":m.mediaMetadata.title.toString()});
            JSONArray refs=PlaylistSyncModel.orderedReferences(v);
            for(int i=0;i<refs.length();i++){JSONObject ref=refs.getJSONObject(i);String id=maps.optString(ref.optString("track_key"));MediaItem m=id.isEmpty()?null:media.get(id);
                if(m==null&&id.isEmpty()&&byName!=null)m=PlaylistNames.find(byName,names.optJSONObject(ref.optString("relative_path")));
                if(m!=null)out.add(m);}
            return out;}
        JSONObject rules=v.getJSONObject("document");if(rules.optBoolean("source_unavailable")||rules.has("source_library")&&!rules.isNull("source_library")&&!rules.optString("source_library").equals(s.getString("library_id")))return out;
        JSONObject catalog=s.getJSONObject("catalog");Iterator<String> keys=catalog.keys();while(keys.hasNext()){String key=keys.next();MediaItem m=media.get(maps.optString(key));if(m==null)continue;JSONObject ref=catalog.getJSONObject(key);boolean allowed=PhoneSmartRules.contains(rules.optJSONArray("allowed"),key),member=false;JSONArray sources=rules.optJSONArray("playlist_sources");if(sources!=null)for(int i=0;i<sources.length();i++)member|=PhoneSmartRules.contains(sources.getJSONObject(i).optJSONArray("songs"),key);
            boolean folder=false;JSONArray folders=rules.optJSONArray("folders");if(folders!=null)for(int i=0;i<folders.length();i++){String f=folders.getString(i);folder|=f.isEmpty()||f.equals(".")||ref.getString("relative_path").startsWith(f.endsWith("/")?f:f+"/");}
            boolean defaultAllowed=allowed||(!rules.optBoolean("restrict_allowed")&&(rules.optJSONArray("allowed")==null||rules.getJSONArray("allowed").length()==0))||folder&&(rules.optJSONArray("allowed")==null||rules.getJSONArray("allowed").length()==0);
            boolean source=member||defaultAllowed&&(folder||!rules.optBoolean("restrict_folders")&&(folders==null||folders.length()==0));
            if(!source)continue;String path=ref.getString("relative_path").toLowerCase(Locale.ROOT);JSONObject prep=DjEngine.preparation(m);String kind=PhoneSmartRules.extensions(prep).optString("media_kind",PhoneSmartRules.extensions(prep).optString("media_kind_detected","music"));boolean spoken=false;for(String genre:PhoneSmartRules.genres(m))if(Arrays.asList("audiobook","audiobooks","speech","spoken word","podcast","podcasts","lecture","lectures").contains(genre.toLowerCase(Locale.ROOT)))spoken=true;if(!allowed&&!member&&(spoken||!kind.equals("music")||path.matches(".*(^|/)(podcasts|audiobooks|speeches|lectures|spoken word)/.*")))continue;
            JSONObject local=PlaylistSyncModel.copy(rules);for(String field:new String[]{"excluded","preferred"}){JSONArray values=new JSONArray(),raw=rules.optJSONArray(field);if(raw!=null)for(int i=0;i<raw.length();i++){String mapped=maps.optString(raw.getString(i));if(!mapped.isEmpty())values.put(mapped);}local.put(field,values);}
            if(PhoneSmartRules.matches(c,m,local))out.add(m);
        }return out;
    }
    /** Read-only access never enables definition sync or starts a music backup. */
    private static JSONObject assetAccess(Context c,JSONObject captured,java.util.function.BooleanSupplier wanted)throws Exception {
        final JSONObject saved;
        synchronized(LOCK){if(!wanted.getAsBoolean()||!assetCurrent(c,captured))throw new IOException("Selected Library changed");saved=credential(c,active(c));}
        LibraryDiscovery.Host verified=LibraryDiscovery.probe(saved.getString("base"));
        if(!verified.matches(captured.getString("server_id"),captured.getString("library_id")))throw new IOException("Library identity changed; saved password was not sent");
        synchronized(LOCK){
            if(!wanted.getAsBoolean()||!assetCurrent(c,captured))throw new IOException("Selected Library changed; current music was kept");
            // The verified origin is the same selected authority, never an alternate host.
            saved.put("base",verified.base);
            String key=active(c);JSONObject state=read(c,key);state.put("server_name",verified.name);write(c,key,state);
            c.getSharedPreferences("playlist-sync-selection",0).edit().putString("name",verified.name).apply();
            return saved;
        }
    }
    static final class DownloadPlan {
        final JSONObject captured,access;final CastLibraryModel.Snapshot snapshot;
        DownloadPlan(JSONObject c,JSONObject a,CastLibraryModel.Snapshot s){captured=c;access=a;snapshot=s;}
    }
    static DownloadPlan downloadPlan(Context c,JSONObject list,java.util.function.BooleanSupplier wanted)throws Exception {
        if(list.optBoolean("_sync_pending")||list.optBoolean("_sync_blocked"))throw new IOException("Finish syncing this playlist before downloading its server copy");
        JSONObject captured=stateFor(c,list),access;
        access=assetAccess(c,captured,wanted);
        PlaylistSyncHttp http=new PlaylistSyncHttp(access.getString("base"),access.getString("password"),captured.getString("server_id"),captured.getString("library_id"));
        CastLibraryModel.Snapshot snapshot=PlaylistSyncPlayback.resolve(path->{PlaylistSyncHttp.Reply reply=http.request(path,null);if(reply.code!=200)throw new IOException(PlaylistSyncHttp.snapshotFailure(reply.code,reply.body));return reply.body;},()->{synchronized(LOCK){return wanted.getAsBoolean()&&assetCurrent(c,captured);}},captured.getString("server_id"),captured.getString("library_id"),list.getJSONObject("_sync_envelope"));
        return new DownloadPlan(captured,access,snapshot);
    }
    interface DownloadCommit {void run()throws Exception;}
    static void commitDownload(Context c,DownloadPlan plan,DownloadCommit commit)throws Exception{synchronized(LOCK){if(!assetCurrent(c,plan.captured))throw new IOException("Selected server changed; previous offline copy kept");commit.run();}}
    static boolean downloadCurrent(Context c,DownloadPlan plan)throws Exception {synchronized(LOCK){return assetCurrent(c,plan.captured);}}
    static final class StreamedPlaylist {
        final JSONObject captured; final List<MediaItem> items; final String token;
        StreamedPlaylist(JSONObject state,List<MediaItem> songs,String key){captured=state;items=songs;token=key;}
    }
    static JSONObject contents(Context c,JSONObject list,java.util.function.BooleanSupplier wanted)throws Exception {
        JSONObject captured=stateFor(c,list),access=assetAccess(c,captured,wanted);
        PlaylistSyncHttp http=new PlaylistSyncHttp(access.getString("base"),"","","");
        JSONObject data=PlaylistContentsData.fetch(path->{PlaylistSyncHttp.Reply reply=http.request(path,null);if(reply.code!=200)throw new IOException(PlaylistSyncHttp.snapshotFailure(reply.code,reply.body));return reply.body;},
            ()->{synchronized(LOCK){return wanted.getAsBoolean()&&assetCurrent(c,captured);}},captured.getString("server_id"),captured.getString("library_id"),list.getJSONObject("_sync_envelope"));
        synchronized(LOCK){if(!wanted.getAsBoolean()||!assetCurrent(c,captured))throw new IOException("Selected server changed; reopen the song list");PlaylistContentsCache.write(c,list,captured,data);}
        return data;
    }
    static StreamedPlaylist stream(Context c,JSONObject list,java.util.function.BooleanSupplier wanted)throws Exception {
        if(list.optBoolean("_sync_pending")||list.optBoolean("_sync_blocked"))
            throw new IOException("Finish syncing or review this playlist's changes before playing its saved server version");
        JSONObject captured=stateFor(c,list),access;
        access=assetAccess(c,captured,wanted);
        String base=access.getString("base"),password=access.getString("password"),server=captured.getString("server_id"),library=captured.getString("library_id");
        PlaylistSyncHttp http=new PlaylistSyncHttp(base,password,server,library);
        CastLibraryModel.Snapshot snapshot=PlaylistSyncPlayback.resolve(path->{PlaylistSyncHttp.Reply reply=http.request(path,null);if(reply.code!=200)throw new IOException(PlaylistSyncHttp.snapshotFailure(reply.code,reply.body));return reply.body;},()->{synchronized(LOCK){return wanted.getAsBoolean()&&assetCurrent(c,captured);}},server,library,list.getJSONObject("_sync_envelope"));
        JSONObject prepared=PrivateLibraryPlayback.prepare(new JSONObject().put("base",base).put("password",password).put("server_id",server).put("library_id",library).put("tracks",snapshot.paths).put("titles",snapshot.titles).put("preparations",snapshot.preparations));
        String token=prepared.getString("token");
        synchronized(LOCK){if(!wanted.getAsBoolean()||!assetCurrent(c,captured)){PrivateLibraryPlayback.discard(token);throw new IOException("Selected server changed; current playback was kept");}List<MediaItem> streamed=PrivateLibraryPlayback.take(token);return new StreamedPlaylist(captured,phoneCopiesFirst(c,list,captured,snapshot.paths,streamed),token);}
    }
    /**
     * Each song plays from the phone when the phone has it (a mapped file or
     * a song with the same artist, title and version), else from the server.
     * {@code paths} and {@code streamed} are in the same order.
     */
    static List<MediaItem> phoneCopiesFirst(Context c,JSONObject list,JSONObject state,JSONArray paths,List<MediaItem> streamed){
        try{
            JSONObject maps=state.optJSONObject("mappings");if(maps==null)maps=new JSONObject();
            JSONObject names=list.getJSONObject("_sync_envelope").getJSONObject("document").optJSONObject("_amp_names");
            Map<String,MediaItem> media=new LinkedHashMap<>();for(MediaItem m:media(c))media.put(m.mediaId,m);
            Map<String,MediaItem> byName=names==null?null:PlaylistNames.index(media.values(),m->new String[]{m.mediaMetadata.artist==null?"":m.mediaMetadata.artist.toString(),m.mediaMetadata.title==null?"":m.mediaMetadata.title.toString()});
            double target=PlaybackLoudness.config(state.optJSONObject("playback"));
            // Songs picked for offline use play from the phone too, server or not.
            Map<String,MediaItem> downloaded=LibraryOffline.downloadedByTrackKey(c,list);
            List<MediaItem> out=new ArrayList<>(streamed.size());
            for(int i=0;i<streamed.size();i++){
                String path=i<paths.length()?paths.optString(i):"";MediaItem local=null;
                String id=path.isEmpty()?"":maps.optString(PlaylistSyncModel.trackKey(path));
                if(!id.isEmpty())local=media.get(id);
                if(local==null&&id.isEmpty()&&byName!=null&&!path.isEmpty())local=PlaylistNames.find(byName,names.optJSONObject(path));
                if(local==null&&!path.isEmpty())local=downloaded.get(PlaylistSyncModel.trackKey(path));
                out.add(local==null?streamed.get(i):PlaybackLoudness.withTarget(local,target));
            }
            return out;
        }catch(Exception keepStreaming){return new ArrayList<>(streamed);}
    }
    static void playStream(Context c,StreamedPlaylist prepared,Runnable play)throws Exception {
        synchronized(LOCK){if(!assetCurrent(c,prepared.captured))throw new IOException("Selected server changed; current playback was kept");play.run();}
    }
    static boolean canChangeVisibility(Context c, JSONObject list) throws Exception {
        JSONObject envelope=list.optJSONObject("_sync_envelope");
        return envelope!=null && DeviceKey.id(c).equals(envelope.optString("owner_device"))
            && !list.optBoolean("_sync_pending") && !list.optBoolean("_sync_blocked")
            && stateFor(c,list).optBoolean("playlist_visibility");
    }

    static void changeVisibility(Context c, JSONObject list, String visibility) throws Exception {
        if(!canChangeVisibility(c,list))throw new IOException("Only the owner can change who sees this playlist");
        JSONObject captured=stateFor(c,list), envelope=list.getJSONObject("_sync_envelope");
        JSONObject access=assetAccess(c,captured,()->true);
        PlaylistSyncHttp http=new PlaylistSyncHttp(access.getString("base"),"",captured.getString("server_id"),captured.getString("library_id"));
        String id=android.net.Uri.encode(envelope.getString("document_id"));
        JSONObject change=new JSONObject().put("visibility",visibility).put("expected_revision",envelope.get("revision"));
        PlaylistSyncHttp.Reply reply=http.put("/api/sync/v1/playlists/"+id+"/visibility",change);
        if(reply.code!=204)throw new IOException(reply.code==409?"This playlist changed. Open it again to set visibility.":"Could not change who sees this playlist. Try again when the server is online.");
        wake(c);
    }

    static PlaylistSyncHttp livePeerConnection(Context c)throws Exception{
        String key=active(c);
        synchronized(LOCK){
            if(key.isEmpty()||!subscriptionReady(key))throw new IOException("Connect to a paired Library server first.");
            JSONObject state=read(c,key);
            return new PlaylistSyncHttp(state.getString("base"),"",state.getString("server_id"),state.getString("library_id"));
        }
    }
    static boolean supportsSharing(Context c) {
        synchronized(LOCK){
            try{
                String key=active(c);
                return !key.isEmpty()&&read(c,key).optBoolean("playlist_access");
            }catch(Exception ignored){return false;}
        }
    }

    static JSONObject shareRequest(Context c, JSONObject list, String path, JSONObject body) throws Exception {
        JSONObject captured;
        synchronized(LOCK){
            String key=active(c);
            if(key.isEmpty()||list!=null&&!key.equals(list.optString("_sync_binding")))
                throw new IOException("Choose the server for this playlist first");
            captured=read(c,key).put("_asset_generation",bindingGeneration);
            if(!captured.optBoolean("playlist_access"))throw new IOException("Update this server to share playlists");
        }
        JSONObject access=assetAccess(c,captured,()->true);
        PlaylistSyncHttp http=new PlaylistSyncHttp(access.getString("base"),"",captured.getString("server_id"),captured.getString("library_id"));
        PlaylistSyncHttp.Reply reply=http.request(path,body);
        if(reply.code!=200)throw new IOException(reply.body.optString("error","Could not reach this playlist. Check that the server is online."));
        if(body!=null)wake(c);
        return reply.body;
    }
    static void review(Context c,JSONObject list,String choice,JSONObject reviewed)throws Exception {
        String key=list.getString("_sync_binding"),id=list.getJSONObject("_sync_envelope").getString("document_id");
        synchronized(LOCK){
            JSONObject state=read(c,key);
            PlaylistSyncModel.resolveReviewedConflict(state,id,reviewed,choice);
            write(c,key,state);
        }
        wake(c);
        changed();
    }
    static JSONObject rememberedAccess(Context c,String base,String server,String library)throws Exception {synchronized(LOCK){String key=hash(server+"\n"+library);JSONObject saved=credential(c,key);if(!base.equals(saved.getString("base"))||!server.equals(saved.getString("server_id"))||!library.equals(saved.getString("library_id")))throw new IOException("No remembered access for this selected authority");return new JSONObject().put("password",saved.getString("password"));}}
    static void requireBinding(Context c,String server,String library)throws Exception {synchronized(LOCK){String key=hash(server+"\n"+library);JSONObject state=read(c,key);if(!selected(c,key,state)||!server.equals(state.getString("server_id"))||!library.equals(state.getString("library_id")))throw new IOException("Enable sync for this exact selected server/library first");}}
    static void createBound(Context c,String server,String library,boolean smart,String name)throws Exception {synchronized(LOCK){requireBinding(c,server,library);create(c,smart,name,null);}}
    static void saveBound(Context c,String server,String library,JSONObject envelope,JSONObject document)throws Exception {synchronized(LOCK){requireBinding(c,server,library);String key=hash(server+"\n"+library);JSONObject state=read(c,key);PlaylistSyncModel.save(state,envelope,document);write(c,key,state);}wake(c);changed();}
    static boolean enabled(Context c)throws Exception {synchronized(LOCK){String key=active(c);return !key.isEmpty()&&selected(c,key,read(c,key));}}
    static JSONObject publicationState(Context c)throws Exception {synchronized(LOCK){String key=active(c);JSONObject state=read(c,key);if(!selected(c,key,state))throw new IOException("Enable sync with your chosen server first");return PlaylistSyncModel.copy(state).put("_publication_generation",selectionGeneration);}}
    private static boolean assetCurrent(Context c,JSONObject captured)throws Exception{
        String key=hash(captured.getString("server_id")+"\n"+captured.getString("library_id"));
        if(captured.optLong("_asset_generation",-1)!=bindingGeneration||!key.equals(active(c)))return false;
        JSONObject current=read(c,key);return captured.getString("server_id").equals(current.getString("server_id"))&&captured.getString("library_id").equals(current.getString("library_id"));
    }
    private static boolean searchCurrent(Context c,JSONObject captured)throws Exception {
        String key=hash(captured.getString("server_id")+"\n"+captured.getString("library_id"));
        return captured.getLong("_publication_generation")==selectionGeneration&&selected(c,key,read(c,key));
    }
    static PlaylistSyncSearch.Result searchCatalog(Context c,JSONObject captured,String query,PlaylistSyncSearch.Cancel cancel)throws Exception {
        JSONObject sealed; synchronized(LOCK){if(!searchCurrent(c,captured))throw new IOException("Selected server changed; reopen search");sealed=credential(c,active(c));}
        String base=sealed.getString("base"),server=captured.getString("server_id"),library=captured.getString("library_id");
        PlaylistSyncHttp publicHttp=new PlaylistSyncHttp(base,"","","");PlaylistSyncHttp privateHttp=new PlaylistSyncHttp(base,sealed.getString("password"),server,library);
        return PlaylistSyncSearch.fetch(path->publicHttp.request(path,null,cancel),path->privateHttp.request(path,null,cancel),()->{synchronized(LOCK){return searchCurrent(c,captured);}},cancel,server,library,query);
    }
    static PlaylistSyncSearch.Result searchSavedCatalog(Context c,JSONObject captured,String query,PlaylistSyncSearch.Cancel cancel)throws Exception {
        JSONObject snapshot;
        synchronized(LOCK){
            if(!searchCurrent(c,captured))throw new IOException("Selected server changed; reopen saved songs");
            snapshot=read(c,active(c));
        }
        return PlaylistSyncSearch.saved(snapshot,query,cancel);
    }
    static JSONObject rememberSearchChoice(Context c,JSONObject captured,PlaylistSyncSearch.Result result,String key,PlaylistSyncSearch.Cancel cancel)throws Exception {
        synchronized(LOCK){String binding=hash(captured.getString("server_id")+"\n"+captured.getString("library_id"));JSONObject state=read(c,binding);
            JSONObject reference=PlaylistSyncSearch.mergeChoice(state,result,key,captured.getString("server_id"),captured.getString("library_id"),searchCurrent(c,captured),cancel);
            write(c,binding,state);return reference;
        }
    }
    static void deliverSearchChoice(Context c,JSONObject captured,PlaylistSyncSearch.Cancel cancel,java.util.concurrent.Callable<Void> apply)throws Exception {
        synchronized(LOCK){
            boolean current=captured.optLong("_publication_generation",-1)==selectionGeneration
                && hash(captured.getString("server_id")+"\n"+captured.getString("library_id")).equals(active(c));
            PlaylistSyncSearch.deliver(current,cancel,apply);
        }
    }
    static void publishLocal(Context c,String server,String library,long expectedGeneration,JSONObject local,JSONObject selected,boolean allLibrary)throws Exception {
        synchronized(LOCK){requireBinding(c,server,library);if(expectedGeneration!=selectionGeneration)throw new IOException("Selected server changed; reopen publication review");String key=active(c);JSONObject state=read(c,key);if(!selected(c,key,state))throw new IOException("Selected server changed; reopen publication review");
            JSONObject envelope=PlaylistSyncDraft.prepare(local,state,selected,allLibrary,UUID.randomUUID().toString());
            PlaylistSyncModel.save(state,envelope,envelope.getJSONObject("document"));write(c,key,state);
        }phase=Phase.WAITING;status="Phone draft retained; publication queued for server acknowledgment.";wake(c);changed();
    }
    static void create(Context c, boolean smart, String name, String visibility) throws Exception {
        String key=active(c);
        boolean visibilitySupported;
        synchronized(LOCK){
            JSONObject state=read(c,key);
            if(!selected(c,key,state))throw new IOException("Enable sync with this server before creating a shared playlist");
            String id=UUID.randomUUID().toString();
            JSONObject document=new JSONObject().put("name",name).put("companion_available",false);
            if(smart){
                document.put("id",id).put("style","steady").put("folders",new JSONArray()).put("playlist_sources",new JSONArray())
                    .put("allowed",new JSONArray()).put("excluded",new JSONArray()).put("preferred",new JSONArray())
                    .put("restrict_allowed",false).put("restrict_folders",false).put("fallback","relax_recent")
                    .put("recent_repeat",5).put("use_manual_cues",true);
                ContentPolicy.apply(document,ContentPolicy.AVOID_EXPLICIT);
            }else{
                document.put("version",1).put("tracks",new JSONArray());
            }
            JSONObject envelope=new JSONObject().put("document_id",(smart?"smart_":"normal_")+id)
                .put("kind",smart?"smart":"normal").put("document_version",smart?Math.max(2,PhoneSmartRules.requiredVersion(document)):1)
                .put("new_document",true).put("revision",smart?state.opt("smart_revision"):JSONObject.NULL).put("document",document);
            if(visibility!=null)envelope.put("creation_visibility",visibility);
            PlaylistSyncModel.save(state,envelope,document);
            write(c,key,state);
            visibilitySupported=state.optBoolean("playlist_visibility");
        }
        phase=Phase.WAITING;
        status=visibility!=null&&!visibilitySupported
            ?"Playlist saved on this phone. Backing it up with this visibility needs a server update."
            :"Playlist saved on this phone. Waiting to sync.";
        wake(c);
        changed();
    }
}
