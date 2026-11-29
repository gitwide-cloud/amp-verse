package cloud.gitwide.ampverse;
import org.json.*;
/** Display-only projection; discovery and optimistic commands never prove active casting. */
final class CastIdentity {
 final String source,receivers,badge;final boolean player;
 private CastIdentity(String source,String receivers,String badge,boolean player){this.source=source;this.receivers=receivers;this.badge=badge;this.player=player;}
 static CastIdentity read(JSONObject snapshot){
  JSONObject cast=snapshot.optJSONObject("casting");
  if(cast==null||cast.optInt("version")!=1||snapshot.optString("server_id").isEmpty()||snapshot.optString("station_id").isEmpty()||!snapshot.optString("server_id").equals(cast.optString("owner_server_id"))||!snapshot.optString("station_id").equals(cast.optString("owner_station_id")))return null;
  String host=label(cast.optString("host_label"),"Selected host"),source=label(cast.optString("source_label"),"Station program");
  StringBuilder receivers=new StringBuilder(),badges=new StringBuilder();JSONArray outputs=cast.optJSONArray("outputs");
  if(outputs!=null)for(int i=0;i<outputs.length();i++){
   JSONObject output=outputs.optJSONObject(i);if(output==null)continue;
   String protocol=output.optString("protocol"),name=protocol.equals("google_cast")?"Google":protocol.equals("dlna")?"DLNA":"";if(name.isEmpty())continue;
   String state=output.optString("state");boolean active=snapshot.optBoolean("running")&&output.optBoolean("confirmed_active")&&output.optBoolean("controller_active")&&state.equals("playing");
   if(receivers.length()>0)receivers.append("\n");
   receivers.append(host).append(" · ").append(source).append(" → ").append(label(output.optString("receiver_name"),name+" receiver")).append(" · ").append(active?"Casting":state.equals("connecting")?"Connecting":state.equals("stale")?"Status stale":state.equals("playing")?"Unverified":state.equals("paused")?"Paused":"Not casting");
   if(active){if(badges.length()>0)badges.append(" · ");badges.append(name).append(" CASTING");}
  }
  return new CastIdentity(host+" · "+source,receivers.toString(),badges.toString(),"player".equals(cast.optString("control_target")));
 }
 static CastIdentity discovered(JSONObject snapshot,String identity,long received,long now){
  if(now<received||now-received>=15000||!identity.equals(snapshot.optString("server_id")+"/"+snapshot.optString("station_id")))return null;
  return read(snapshot);
 }
 static String playerControls(String selectedBase){return selectedBase+"/?control=source#player";}
 static String label(String value,String fallback){String clean=value.replaceAll("[\\p{Cntrl}\\p{Cf}]"," ").trim();if(clean.isEmpty()||clean.length()>100||clean.contains("://")||clean.matches(".*\\b(?:[0-9]{1,3}\\.){3}[0-9]{1,3}\\b.*")||clean.contains("@"))return fallback;return clean;}
}
