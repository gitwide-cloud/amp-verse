package cloud.gitwide.ampverse;
import org.json.*;

/** One displayed playlist per local draft; server copies remain durable sync documents. */
final class PhonePlaylistProjection {
 static JSONObject marker(JSONObject document){
  JSONObject tag=document.optJSONObject("phone_sync");if(tag==null||!"1".equals(String.valueOf(tag.opt("version"))))return null;
  String kind=tag.optString("kind"),owner=tag.optString("owner"),local=tag.optString("local_id");
  if(!(kind.equals("playlist")||kind.equals("source"))||owner.isEmpty()||owner.length()>80||!owner.matches("[A-Za-z0-9_-]+")||local.isEmpty()||local.length()>256||local.chars().anyMatch(Character::isISOControl))return null;
  return tag;
 }
 static JSONObject tag(String kind,String owner,String local)throws JSONException{return new JSONObject().put("version",1).put("kind",kind).put("owner",owner).put("local_id",local);}
 static JSONArray merge(JSONArray local,JSONArray server,String owner)throws JSONException{
  JSONArray result=new JSONArray();java.util.Map<String,Integer> positions=new java.util.HashMap<>();java.util.Map<String,JSONObject> originals=new java.util.HashMap<>();
  for(int n=0;n<local.length();n++){JSONObject list=PlaylistSyncModel.copy(local.getJSONObject(n));result.put(list);positions.put(list.getString("id"),n);originals.put(list.getString("id"),list);}
  for(int n=0;n<server.length();n++){
   JSONObject row=server.getJSONObject(n),envelope=row.optJSONObject("_sync_envelope"),document=envelope==null?null:envelope.optJSONObject("document");JSONObject marker=document==null?null:marker(document);
   if(marker!=null&&marker.getString("kind").equals("source"))continue;
   String localId=marker==null?"":marker.optString("local_id");JSONObject original=marker!=null&&owner.equals(marker.optString("owner"))?originals.get(localId):null;
   JSONObject copy=PlaylistSyncModel.copy(row);
   if(original!=null){copy.put("id",localId).put("_phone_local_draft",PlaylistSyncModel.copy(original)).put("_phone_sync_copy",true);result.put(positions.get(localId),copy);}
   else result.put(copy);
  }
  return result;
 }
 static JSONObject draft(JSONObject projected)throws JSONException{
  JSONObject local=PlaylistSyncModel.copy(projected);for(String field:new String[]{"_sync_copy","_sync_copy_binding","_sync_copy_pending","_sync_copy_blocked","_phone_local_draft","_phone_sync_copy"})local.remove(field);return local;
 }
}
