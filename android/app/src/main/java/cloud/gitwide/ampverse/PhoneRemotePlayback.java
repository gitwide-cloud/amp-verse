package cloud.gitwide.ampverse;
import android.content.Context;
import android.os.*;
import androidx.media3.common.*;
import java.util.*;
import java.util.concurrent.*;
import org.json.*;
/** Main-thread adapter; remote discovery and reads never claim a playback owner. */
final class PhoneRemotePlayback implements PhoneRemoteServer.Backend {
 private final java.util.function.BooleanSupplier authorized;private final Context context;private final Handler main=new Handler(Looper.getMainLooper());private String playlist="";
 PhoneRemotePlayback(Context context,java.util.function.BooleanSupplier authorized){this.context=context.getApplicationContext();this.authorized=authorized;}
 private <T>T onMain(Callable<T> work)throws Exception{if(Looper.myLooper()==Looper.getMainLooper())return work.call();FutureTask<T> task=new FutureTask<>(work);main.post(task);try{return task.get(4,TimeUnit.SECONDS);}catch(Exception error){task.cancel(false);throw new java.io.IOException("Phone playback is unavailable",error);}}
 private static Player player()throws java.io.IOException{Player p=PlaybackService.player();if(p==null)throw new java.io.IOException("Phone player is unavailable");return p;}
 private static boolean dj(){return PlaybackService.owner().equals("dj");}
 private static DjEngine engine()throws java.io.IOException{DjEngine e=PlaybackService.existingDj();if(e==null)throw new java.io.IOException("DJ source is unavailable");return e;}
 private static int current(DjEngine e){return e.fader<.5f?0:1;}
 private void localSource()throws Exception{Player p=dj()?engine().decks[current(engine())]:player();MediaItem item=p.getCurrentMediaItem();if(item==null||item.localConfiguration==null||PhoneSourceIdentity.receiver(item.localConfiguration.uri.toString(),context.getSharedPreferences("settings",0).getString("cast-server","")))throw new java.io.IOException("Choose local phone Player or DJ music before remote control");}
 public JSONObject state()throws Exception{return onMain(()->{boolean ownedDj=dj();Player p=ownedDj?engine().decks[current(engine())]:player();MediaItem item=p.getCurrentMediaItem();boolean active=p.getPlayWhenReady()&&p.getPlaybackState()!=Player.STATE_ENDED;return new JSONObject().put("amp",new JSONObject().put("current_song",item==null?JSONObject.NULL:String.valueOf(item.mediaMetadata.title)).put("playback_state",active?"playing":item==null?"stopped":"paused").put("auto_dj_enabled",ownedDj&&engine().auto).put("master_level",ownedDj?engine().master:p.getVolume()).put("playlist",playlist.isEmpty()?JSONObject.NULL:playlist)).put("decks",new JSONArray());});}
 public JSONArray playlists()throws Exception{return onMain(()->{JSONArray saved=PhonePlaylists.read(context),result=new JSONArray();for(int i=0;i<Math.min(saved.length(),256);i++){JSONObject list=saved.getJSONObject(i);result.put(new JSONObject().put("id",list.getString("id")).put("name",list.optString("name","Playlist")).put("kind",list.optBoolean("smart")?"smart":"regular"));}return result;});}
 public void command(JSONObject c)throws Exception{PhoneRemoteServer.validate(c);onMain(()->{if(!authorized.getAsBoolean())throw new java.io.IOException("Phone control session changed. Reconnect.");localSource();String action=c.getString("action");boolean ownedDj=dj();DjEngine e=ownedDj?engine():null;Player p=ownedDj?e.decks[current(e)]:player();switch(action){
  case "play":if(ownedDj)e.play(current(e));else{if(p.getPlaybackState()==Player.STATE_IDLE)p.prepare();p.play();}break;
  case "pause":if(ownedDj){e.auto(false);e.pause(0);e.pause(1);}else p.pause();break;
  case "stop":if(ownedDj){e.auto(false);e.stop(0);e.stop(1);e.stopSamplerPads();}else p.stop();break;
  case "player_next":if(ownedDj){if(!e.remoteMixNext())throw new java.io.IOException(e.message);}else if(p.hasNextMediaItem())p.seekToNextMediaItem();else throw new java.io.IOException("No next song in this playlist");break;
  case "auto_dj":if(ownedDj)e.auto(c.getBoolean("enabled"));else if(c.getBoolean("enabled")){List<MediaItem> items=new ArrayList<>();for(int i=p.getCurrentMediaItemIndex();i<p.getMediaItemCount();i++)items.add(p.getMediaItemAt(i));DjEngine target=PlaybackService.dj();if(target==null)throw new java.io.IOException("DJ engine unavailable");target.queue(items);target.auto(true);}break;
  case "mix_next":if(!ownedDj)throw new java.io.IOException("Mix now requires the phone DJ source");if(!e.remoteMixNext())throw new java.io.IOException(e.message);break;
  case "adjust_volume":float volume=(float)Math.max(0,Math.min(1,(ownedDj?e.master:p.getVolume())+c.getDouble("delta")));if(ownedDj){e.master=volume;e.setFader(e.fader);}else p.setVolume(volume);break;
  case "load_playlist":case "load_smart_playlist":switchPlaylist(c.getString("playlist"),ownedDj,p,e);break;
  default:throw new java.io.IOException("Unsupported source control");
 }return null;});}
 private void switchPlaylist(String id,boolean ownedDj,Player p,DjEngine e)throws Exception{
  JSONArray lists=PhonePlaylists.read(context);JSONObject selected=null;for(int i=0;i<lists.length();i++)if(id.equals(lists.getJSONObject(i).optString("id"))){selected=lists.getJSONObject(i);break;}if(selected==null)throw new java.io.IOException("Playlist is unavailable");List<MediaItem> items=PhonePlaylists.tracks(context,selected);if(items.isEmpty()||items.size()>2000)throw new java.io.IOException("Choose an available playlist with at most 2000 songs");LibraryOffline.requireCurrent(context,items);boolean playing=p.getPlayWhenReady();
  if(ownedDj){boolean automatic=e.auto;int deck=current(e);e.auto(false);e.pause(0);e.pause(1);e.queue(items,selected);e.load(deck,items.get(0),0);e.setFader(deck);if(e.decks[deck].getCurrentMediaItem()==null||!items.get(0).mediaId.equals(e.decks[deck].getCurrentMediaItem().mediaId))throw new java.io.IOException("Playlist source became unavailable");if(playing)e.play(deck);if(automatic&&playing)e.auto(true);}else{p.setMediaItems(items);p.prepare();if(playing)p.play();else p.pause();}playlist=selected.optString("name","Playlist");
 }
}
