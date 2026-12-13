package cloud.gitwide.ampverse;
import android.content.Context;
import android.os.*;
import androidx.media3.common.*;
import java.util.*;
import java.util.concurrent.*;
import org.json.*;
/** Main-thread adapter; remote discovery and reads never claim a playback owner. */
final class PhoneRemotePlayback implements PhoneRemoteServer.Backend {
 private final java.util.function.BooleanSupplier authorized;private final Context context;private final Handler main=new Handler(Looper.getMainLooper());private String playlist="";private final java.util.concurrent.atomic.AtomicLong commands=new java.util.concurrent.atomic.AtomicLong();
 private final ThreadPoolExecutor resolver=new ThreadPoolExecutor(1,1,0,TimeUnit.MILLISECONDS,new SynchronousQueue<>(),r->{Thread t=new Thread(r,"phone-remote-playlist");t.setDaemon(true);return t;});
 private static final class Resolved {final JSONObject list;final List<MediaItem> items;final PlaylistSync.StreamedPlaylist stream;Resolved(JSONObject l,List<MediaItem> i,PlaylistSync.StreamedPlaylist s){list=l;items=i;stream=s;}}
 public void close(){commands.incrementAndGet();resolver.shutdownNow();}
 private static void discard(Resolved resolved){if(resolved!=null&&resolved.stream!=null)PrivateLibraryPlayback.discard(resolved.stream.token);}

 PhoneRemotePlayback(Context context,java.util.function.BooleanSupplier authorized){this.context=context.getApplicationContext();this.authorized=authorized;}
 private <T>T onMain(Callable<T> work)throws Exception{return onMain(System.nanoTime()+TimeUnit.SECONDS.toNanos(4),work);}
 private <T>T onMain(long deadline,Callable<T> work)throws Exception{
  if(System.nanoTime()>=deadline)throw new java.io.IOException("Source request expired; current playback was kept");
  if(Looper.myLooper()==Looper.getMainLooper())return work.call();FutureTask<T> task=new FutureTask<>(work);main.post(task);
  try{return task.get(Math.max(1,deadline-System.nanoTime()),TimeUnit.NANOSECONDS);}
  catch(ExecutionException error){Throwable cause=error.getCause();if(cause instanceof Exception)throw (Exception)cause;throw new java.io.IOException("Phone playback is unavailable",cause);}
  catch(Exception error){task.cancel(false);if(error instanceof InterruptedException)Thread.currentThread().interrupt();throw new java.io.IOException("Source request expired or phone playback changed; current playback was kept",error);}
 }

 private static Player player()throws java.io.IOException{Player p=PlaybackService.player();if(p==null)throw new java.io.IOException("Phone player is unavailable");return p;}
 private static boolean dj(){return PlaybackService.owner().equals("dj");}
 private static DjEngine engine()throws java.io.IOException{DjEngine e=PlaybackService.existingDj();if(e==null)throw new java.io.IOException("DJ source is unavailable");return e;}
 private static int current(DjEngine e){return e.fader<.5f?0:1;}
 private void localSource()throws Exception{
  String selected=context.getSharedPreferences("settings",0).getString("cast-server","");
  if(dj()){DjEngine e=engine();boolean local=e.samplesActive();for(int deck=0;deck<2;deck++){MediaItem item=e.decks[deck].getCurrentMediaItem();if(item==null||item.localConfiguration==null)continue;if(PhoneSourceIdentity.receiver(item.localConfiguration.uri.toString(),selected))throw new java.io.IOException("This phone is receiving an AMP station; remote source control is unavailable");local=true;}if(local)return;}
  else{MediaItem item=player().getCurrentMediaItem();if(item!=null&&item.localConfiguration!=null&&!PhoneSourceIdentity.receiver(item.localConfiguration.uri.toString(),selected))return;}
  throw new java.io.IOException("Choose local phone Player or DJ music before remote control");
 }

 public JSONObject state()throws Exception{return onMain(()->{boolean ownedDj=dj();Player p=ownedDj?engine().decks[current(engine())]:player();MediaItem item=p.getCurrentMediaItem();boolean active=p.getPlayWhenReady()&&p.getPlaybackState()!=Player.STATE_ENDED||ownedDj&&engine().samplesActive();return new JSONObject().put("source_intent",PlaybackService.phoneControlIntent()).put("amp",new JSONObject().put("current_song",item==null?(ownedDj&&engine().samplesActive()?"Phone DJ pads":JSONObject.NULL):String.valueOf(item.mediaMetadata.title)).put("playback_state",p.getPlaybackState()==Player.STATE_BUFFERING?"buffering":active?"playing":p.getPlaybackState()==Player.STATE_IDLE?"stopped":"paused").put("position_ms",p.getCurrentPosition()).put("duration_ms",p.getDuration()).put("anchor_monotonic_ms",SystemClock.elapsedRealtime()).put("auto_dj_enabled",ownedDj&&engine().auto).put("master_level",ownedDj?engine().master:p.getVolume()).put("playlist",playlist.isEmpty()?JSONObject.NULL:playlist)).put("decks",new JSONArray());});}
 public JSONArray playlists()throws Exception{JSONArray saved=PhonePlaylists.read(context),result=new JSONArray();for(int i=0;i<Math.min(saved.length(),256);i++){JSONObject list=saved.getJSONObject(i);result.put(new JSONObject().put("id",list.getString("id")).put("name",list.optString("name","Playlist")+(list.has("_sync_envelope")?" · Server":"")).put("source_mode",list.has("_sync_envelope")?"server":"phone").put("kind",list.optBoolean("smart")?"smart":"regular"));}return result;}
 public boolean supportsSongRequests(){return true;}
 private List<MediaItem> requestItems()throws Exception{Map<String,MediaItem> all=new LinkedHashMap<>();for(MediaItem item:LibraryStore.read(context))all.put(item.mediaId,item);for(MediaItem item:onMain(()->dj()?engine().requestItems():Collections.<MediaItem>emptyList()))all.putIfAbsent(item.mediaId,item);return new ArrayList<>(all.values());}
 public JSONObject resources(String query)throws Exception{String needle=query.trim().toLowerCase(Locale.ROOT);JSONArray songs=new JSONArray();int total=0;for(MediaItem item:requestItems()){String title=String.valueOf(item.mediaMetadata.title==null?"Untitled":item.mediaMetadata.title),artist=String.valueOf(item.mediaMetadata.artist==null?"":item.mediaMetadata.artist),album=String.valueOf(item.mediaMetadata.albumTitle==null?"":item.mediaMetadata.albumTitle);if(!(title+" "+artist+" "+album).toLowerCase(Locale.ROOT).contains(needle))continue;total++;if(songs.length()<25)songs.put(new JSONObject().put("id",item.mediaId).put("title",title).put("artist",artist).put("album",album));}return new JSONObject().put("songs",songs).put("total",total);}

 public void command(JSONObject c)throws Exception{command(c,System.nanoTime()+TimeUnit.MILLISECONDS.toNanos(3500));}
 public void command(JSONObject c,long deadline)throws Exception{
  PhoneRemoteServer.validate(c);long epoch=commands.incrementAndGet();
  if(c.getString("action").equals("request_song")){final List<MediaItem> items=requestItems();onMain(deadline,()->{if(!authorized.getAsBoolean()||commands.get()!=epoch||System.nanoTime()>=deadline||!dj())throw new java.io.IOException("DJ source changed or request expired");localSource();MediaItem selected=null;for(MediaItem item:items)if(item.mediaId.equals(c.getString("song"))){selected=item;break;}if(selected==null)throw new java.io.IOException("Requested song is not in this phone library");if(!engine().requestChecked(selected,c.getInt("within")))throw new java.io.IOException(engine().message);return null;});return;}
  if(c.getString("action").equals("load_playlist")||c.getString("action").equals("load_smart_playlist")){switchPlaylist(c.getString("playlist"),epoch,deadline);return;}
  onMain(deadline,()->{if(!authorized.getAsBoolean()||commands.get()!=epoch||System.nanoTime()>=deadline)throw new java.io.IOException("Phone control session changed or request expired. Reconnect.");localSource();String action=c.getString("action");boolean ownedDj=dj();DjEngine e=ownedDj?engine():null;Player p=ownedDj?e.decks[current(e)]:player();switch(action){
  case "play":if(ownedDj){if(p.getCurrentMediaItem()==null)throw new java.io.IOException("Load a phone DJ song before Play");e.play(current(e));}else{if(p.getPlaybackState()==Player.STATE_IDLE)p.prepare();p.play();}break;
  case "pause":if(ownedDj){e.auto(false);e.pause(0);e.pause(1);e.stopSamplerPads();}else p.pause();break;
  case "stop":if(ownedDj){e.auto(false);e.stop(0);e.stop(1);e.stopSamplerPads();}else p.stop();break;
  case "player_next":if(ownedDj){if(!e.remoteMixNext())throw new java.io.IOException(e.message);}else if(p.hasNextMediaItem())p.seekToNextMediaItem();else throw new java.io.IOException("No next song in this playlist");break;
  case "auto_dj":if(ownedDj)e.auto(c.getBoolean("enabled"));else if(c.getBoolean("enabled")){List<MediaItem> items=new ArrayList<>();for(int i=p.getCurrentMediaItemIndex();i<p.getMediaItemCount();i++)items.add(p.getMediaItemAt(i));DjEngine target=PlaybackService.dj();if(target==null)throw new java.io.IOException("DJ engine unavailable");target.queue(items);target.auto(true);}break;
  case "mix_next":if(!ownedDj)throw new java.io.IOException("Mix now requires the phone DJ source");if(!e.remoteMixNext())throw new java.io.IOException(e.message);break;
  case "adjust_volume":float volume=(float)Math.max(0,Math.min(1,(ownedDj?e.master:p.getVolume())+c.getDouble("delta")));if(ownedDj){e.master=volume;e.setFader(e.fader);}else p.setVolume(volume);break;
  default:throw new java.io.IOException("Unsupported source control");
 }return null;});}
 private Resolved resolvePlaylist(String id,java.util.function.BooleanSupplier wanted)throws Exception{
  JSONArray lists=PhonePlaylists.read(context);JSONObject chosen=null;for(int i=0;i<lists.length();i++)if(id.equals(lists.getJSONObject(i).optString("id"))){chosen=lists.getJSONObject(i);break;}
  if(chosen==null)throw new java.io.IOException("Playlist is unavailable");PlaylistSync.StreamedPlaylist prepared=null;
  try{List<MediaItem> items;if(chosen.has("_sync_envelope")){prepared=PlaylistSync.stream(context,chosen,wanted);items=prepared.items;}else items=PhonePlaylists.tracks(context,chosen);
   if(items.isEmpty()||items.size()>2000)throw new java.io.IOException("Choose an available playlist with at most 2000 songs");
   return new Resolved(chosen,items,prepared);
  }catch(Exception failure){if(prepared!=null)PrivateLibraryPlayback.discard(prepared.token);throw failure;}
 }
 private void switchPlaylist(String id,long epoch,long deadline)throws Exception{
  PhoneRemoteSwitch gate=onMain(deadline,()->{if(!authorized.getAsBoolean())throw new java.io.IOException("Phone control session changed");localSource();return new PhoneRemoteSwitch(epoch,PlaybackService.phoneControlIntent(),deadline);});
  java.util.function.BooleanSupplier wanted=()->gate.current(commands.get(),PlaybackService.phoneControlIntent(),authorized.getAsBoolean(),System.nanoTime());
  java.util.concurrent.atomic.AtomicReference<Resolved> staged=new java.util.concurrent.atomic.AtomicReference<>();
  Future<Resolved> work;
  try{work=resolver.submit(()->{Resolved result=resolvePlaylist(id,wanted);staged.set(result);if(!wanted.getAsBoolean()){discard(staged.getAndSet(null));throw new java.io.IOException("Phone source changed or request expired; playback was kept");}return result;});}
  catch(RejectedExecutionException busy){throw new java.io.IOException("A previous playlist preparation is finishing. Retry; current playback was kept");}
  Resolved resolved;
  try{resolved=work.get(Math.max(1,deadline-System.nanoTime()),TimeUnit.NANOSECONDS);staged.compareAndSet(resolved,null);}
  catch(Exception failure){commands.compareAndSet(epoch,epoch+1);work.cancel(true);discard(staged.getAndSet(null));if(failure instanceof InterruptedException)Thread.currentThread().interrupt();Throwable cause=failure instanceof ExecutionException?failure.getCause():failure;throw new java.io.IOException(cause instanceof TimeoutException?"Playlist preparation timed out; current playback was kept":cause.getMessage(),cause);}
  final java.util.concurrent.atomic.AtomicBoolean admitted=new java.util.concurrent.atomic.AtomicBoolean();
  try{onMain(deadline,()->{
    gate.require(commands.get(),PlaybackService.phoneControlIntent(),authorized.getAsBoolean(),System.nanoTime());localSource();LibraryOffline.requireCurrent(context,resolved.items);
    gate.require(commands.get(),PlaybackService.phoneControlIntent(),authorized.getAsBoolean(),System.nanoTime());
    Runnable apply=()->{try{gate.require(commands.get(),PlaybackService.phoneControlIntent(),authorized.getAsBoolean(),System.nanoTime());admitted.set(true);applyPlaylist(resolved.list,resolved.items);}catch(Exception failure){throw new IllegalStateException(failure.getMessage(),failure);}};
    if(resolved.stream==null)apply.run();else PlaylistSync.playStream(context,resolved.stream,apply);return null;
   });
  }finally{if(!admitted.get())discard(resolved);}
 }
 private void applyPlaylist(JSONObject selected,List<MediaItem> items)throws Exception{
  items=PlaylistPlaybackSource.bind(context,items,selected);
  boolean ownedDj=dj();DjEngine e=ownedDj?engine():null;Player p=ownedDj?e.decks[current(e)]:player();boolean playing=p.getPlayWhenReady();
  if(ownedDj){boolean automatic=e.auto;int deck=current(e);e.auto(false);e.pause(0);e.pause(1);e.queue(items,selected);e.load(deck,items.get(0),0);e.setFader(deck);if(e.decks[deck].getCurrentMediaItem()==null||!items.get(0).mediaId.equals(e.decks[deck].getCurrentMediaItem().mediaId))throw new java.io.IOException("Playlist source became unavailable");if(playing)e.play(deck);if(automatic&&playing)e.auto(true);}else{p.setMediaItems(items);p.prepare();if(playing)p.play();else p.pause();}playlist=selected.optString("name","Playlist");
 }
}
