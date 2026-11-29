package cloud.gitwide.ampverse;
import org.json.*;
import java.util.*;

/** Deterministic copies of normal phone playlists; originals and remote conflicts remain intact. */
final class PlaylistSyncAuto {
 static final class Result {final int queued,pending,smart;Result(int q,int p,int s){queued=q;pending=p;smart=s;}}
 static void acknowledged(JSONObject state,JSONObject response)throws JSONException{
  JSONObject canonical=response.optJSONObject("canonical"),history=state.optJSONObject("phone_playlist_backups");if(canonical==null||history==null)return;
  Iterator<String> ids=history.keys();while(ids.hasNext()){JSONObject item=history.getJSONObject(ids.next());if(canonical.getString("document_id").equals(item.optString("server_document_id")))item.put("acknowledged_base",PlaylistSyncModel.copy(canonical));}
 }
 static Result queue(JSONObject state,JSONArray local,String owner)throws JSONException{
  JSONObject history=state.optJSONObject("phone_playlist_backups");if(history==null){history=new JSONObject();state.put("phone_playlist_backups",history);}
  JSONObject music=state.optJSONObject("phone_music_refs");if(music==null)music=new JSONObject();
  int queued=0,pending=0,smart=0;
  if(local.length()>1000)throw new JSONException("Too many phone playlists to sync");
  for(int n=0;n<local.length();n++){
   JSONObject list=local.getJSONObject(n);if(list.has("_sync_envelope"))continue;if(list.optBoolean("smart")){smart++;continue;}
   String localId=list.getString("id"),id=UUID.nameUUIDFromBytes((owner+"\n"+state.getString("library_id")+"\n"+localId).getBytes(java.nio.charset.StandardCharsets.UTF_8)).toString();
   JSONObject selected=new JSONObject();JSONArray songs=list.optJSONArray("songs");boolean complete=true;
   if(songs!=null)for(int i=0;i<songs.length();i++){String phone=songs.getString(i),track=music.optString(phone);if(track.isEmpty()||!state.getJSONObject("catalog").has(track)){complete=false;break;}selected.put(phone,track);}
   if(!complete){pending++;continue;}
   JSONObject envelope=PlaylistSyncDraft.prepare(list,state,selected,false,id),document=envelope.getJSONObject("document");
   JSONObject prior=history.optJSONObject(localId),entry=state.getJSONObject("documents").optJSONObject(envelope.getString("document_id"));
   if(prior==null&&entry!=null&&entry.has("current")){
    JSONObject current=entry.getJSONObject("current");
    if(PlaylistSyncModel.equal(current.getJSONObject("document"),document)){
     history.put(localId,new JSONObject().put("document",PlaylistSyncModel.copy(document)).put("local_snapshot",PlaylistSyncModel.copy(list)).put("server_document_id",current.getString("document_id")).put("acknowledged_base",PlaylistSyncModel.copy(current)).put("original_base",PlaylistSyncModel.copy(current)));
     continue;
    }
    entry.put("blocked",new JSONObject().put("status","phone_copy_requires_review")).put("blocked_message","The existing server copy differs from this phone playlist. Review both copies before replacing either.");pending++;continue;
   }
   if(prior!=null&&entry!=null&&!prior.has("acknowledged_base")&&!entry.has("desired")&&!entry.has("pending")&&!entry.has("blocked")&&entry.has("current"))prior.put("acknowledged_base",PlaylistSyncModel.copy(entry.getJSONObject("current")));
   if(prior!=null&&PlaylistSyncModel.equal(prior.optJSONObject("document"),document))continue;
   if(queued>=16){pending++;continue;}
   if(entry!=null&&entry.has("blocked")){pending++;continue;}
   JSONObject baseline=prior==null?null:prior.optJSONObject("acknowledged_base");
   if(baseline==null&&prior!=null)baseline=prior.optJSONObject("original_base");
   if(baseline!=null)envelope=PlaylistSyncModel.copy(baseline);
   // Saving against the last acknowledged base preserves optimistic conflict detection.
   PlaylistSyncModel.save(state,envelope,document);
   JSONObject retained=prior==null?new JSONObject():PlaylistSyncModel.copy(prior);
   retained.put("document",PlaylistSyncModel.copy(document)).put("local_snapshot",PlaylistSyncModel.copy(list)).put("server_document_id",envelope.getString("document_id"));
   if(!retained.has("original_base"))retained.put("original_base",PlaylistSyncModel.copy(envelope));
   history.put(localId,retained);queued++;
  }
  return new Result(queued,pending,smart);
 }
}
