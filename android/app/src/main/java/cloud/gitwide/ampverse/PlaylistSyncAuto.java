package cloud.gitwide.ampverse;
import org.json.*;
import java.util.*;

/** Deterministic phone copies; originals and remote conflicts remain intact. */
final class PlaylistSyncAuto {
 static final class Result {final int queued,pending,smart;Result(int q,int p,int s){queued=q;pending=p;smart=s;}}
 static String id(JSONObject state,String owner,String localId)throws JSONException{return UUID.nameUUIDFromBytes((owner+"\n"+state.getString("library_id")+"\n"+localId).getBytes(java.nio.charset.StandardCharsets.UTF_8)).toString();}
 static void acknowledged(JSONObject state,JSONObject response)throws JSONException{
  JSONObject canonical=response.optJSONObject("canonical"),history=state.optJSONObject("phone_playlist_backups");if(canonical==null||history==null)return;
  Iterator<String> ids=history.keys();while(ids.hasNext()){JSONObject item=history.getJSONObject(ids.next());if(canonical.getString("document_id").equals(item.optString("server_document_id")))item.put("acknowledged_base",PlaylistSyncModel.copy(canonical));}
 }
 static int copy(JSONObject state,String historyKey,JSONObject envelope,JSONObject document,JSONObject source)throws JSONException{
  JSONObject history=state.optJSONObject("phone_playlist_backups");if(history==null){history=new JSONObject();state.put("phone_playlist_backups",history);}
  JSONObject prior=history.optJSONObject(historyKey),entry=state.getJSONObject("documents").optJSONObject(envelope.getString("document_id"));
  if(prior==null&&entry!=null&&entry.has("current")){
   JSONObject current=entry.getJSONObject("current");
   if(PlaylistSyncModel.equal(current.getJSONObject("document"),document)){
    history.put(historyKey,new JSONObject().put("document",PlaylistSyncModel.copy(document)).put("local_snapshot",PlaylistSyncModel.copy(source)).put("server_document_id",current.getString("document_id")).put("acknowledged_base",PlaylistSyncModel.copy(current)).put("original_base",PlaylistSyncModel.copy(current)));return 0;
   }
   entry.put("blocked",new JSONObject().put("status","phone_copy_requires_review")).put("blocked_message","The existing server copy differs from this phone playlist. Review both copies before replacing either.");return -1;
  }
  if(prior!=null&&PlaylistSyncModel.equal(prior.optJSONObject("document"),document))return 0;
  if(entry!=null&&entry.has("blocked"))return -1;
  JSONObject baseline=prior==null?null:prior.optJSONObject("acknowledged_base");
  if(baseline==null&&prior!=null)baseline=prior.optJSONObject("original_base");
  if(baseline!=null){
   envelope=PlaylistSyncModel.copy(baseline);
   JSONObject current=entry==null?null:entry.optJSONObject("current");
   if("smart".equals(envelope.optString("kind"))&&current!=null&&PlaylistSyncModel.equal(envelope.optJSONObject("document"),current.optJSONObject("document")))envelope.put("revision",current.opt("revision"));
  }
  PlaylistSyncModel.save(state,envelope,document);
  JSONObject retained=prior==null?new JSONObject():PlaylistSyncModel.copy(prior);
  retained.put("document",PlaylistSyncModel.copy(document)).put("local_snapshot",PlaylistSyncModel.copy(source)).put("server_document_id",envelope.getString("document_id"));
  if(!retained.has("original_base"))retained.put("original_base",PlaylistSyncModel.copy(envelope));
  history.put(historyKey,retained);return 1;
 }
 static Result queue(JSONObject state,JSONArray local,String owner)throws JSONException{
  JSONObject music=state.optJSONObject("phone_music_refs");if(music==null)music=new JSONObject();
  int queued=0,pending=0,smart=0;if(local.length()>1000)throw new JSONException("Too many phone playlists to sync");
  for(int n=0;n<local.length();n++){
   JSONObject list=local.getJSONObject(n);if(list.has("_sync_envelope"))continue;if(list.optBoolean("smart")){smart++;continue;}
   String localId=list.getString("id");JSONObject selected=new JSONObject();JSONArray songs=list.optJSONArray("songs");boolean complete=true;
   if(songs!=null)for(int i=0;i<songs.length();i++){String phone=songs.getString(i),track=music.optString(phone);if(track.isEmpty()||!state.getJSONObject("catalog").has(track)){complete=false;break;}selected.put(phone,track);}
   if(!complete||queued>=16){pending++;continue;}
   JSONObject envelope=PlaylistSyncDraft.prepare(list,state,selected,false,id(state,owner,localId));
   envelope.getJSONObject("document").put("phone_sync",PhonePlaylistProjection.tag("playlist",owner,localId));
   int result=copy(state,localId,envelope,envelope.getJSONObject("document"),list);if(result<0)pending++;else queued+=result;
  }
  return new Result(queued,pending,smart);
 }
 static Result queue(JSONObject state,JSONArray local,String owner,PlaylistSyncSmart.Inventory inventory)throws JSONException{
  Result normal=queue(state,local,owner),smart=PlaylistSyncSmart.queue(state,local,owner,inventory);
  return new Result(normal.queued+smart.queued,normal.pending+smart.pending,smart.smart);
 }
}
