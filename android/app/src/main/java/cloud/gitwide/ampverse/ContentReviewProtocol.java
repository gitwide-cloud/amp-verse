package cloud.gitwide.ampverse;

import java.nio.charset.StandardCharsets;
import org.json.*;

/** Field-only Library review. A save receipt never replaces a loaded preparation. */
final class ContentReviewProtocol {
  private ContentReviewProtocol(){}
  /** Off-thread caller; one explicit edit, no retry, discovery or whole-record fallback. */
  static String save(CastClient client,String server,String library,String path,JSONObject baseline,String next)throws Exception{
    JSONObject edit=request(library,path,baseline,next);
    requireHost(client.connect(),server,library);
    return receipt(client.postJson("/api/library/content",edit),server,edit);
  }
  static void requireHost(JSONObject status,String server,String library)throws JSONException{
    JSONObject capabilities=status.optJSONObject("capabilities");
    if(server.isEmpty()||library.isEmpty()||!server.equals(status.optString("server_id"))||!library.equals(status.optString("library_id")))
      throw new JSONException("The selected server library changed. Refresh before marking this song.");
    if(capabilities==null||capabilities.optInt("content_review")!=1)
      throw new JSONException("Update this server before marking song content.");
  }
  static JSONObject request(String library,String path,JSONObject baseline,String next)throws JSONException{
    if(library.isEmpty()||!ContentAdvisory.valid(next))throw new JSONException("Invalid content review");
    CastLibraryModel.path(path);
    if(path.getBytes(StandardCharsets.UTF_8).length>4096)throw new JSONException("Song path is too long");
    Object fingerprint=baseline.opt("source_sha256");
    if(!(fingerprint instanceof String)||!((String)fingerprint).matches("[0-9a-f]{64}"))
      throw new JSONException("Analyse this song before marking its content.");
    JSONObject previous=new JSONObject();
    if(baseline.has("content_advisory"))previous.put("content_advisory",baseline.get("content_advisory"));
    JSONObject edit=new JSONObject().put("library_id",library).put("path",path)
      .put("expected",new JSONObject().put("source_sha256",fingerprint).put("extensions",previous)).put("next",next);
    if(edit.toString().getBytes(StandardCharsets.UTF_8).length>8192)throw new JSONException("Content review is too large");
    return edit;
  }
  /** Validate saved identity; return only the label safe for metadata-only adoption. */
  static String receipt(JSONObject receipt,String server,JSONObject request)throws JSONException{
    Object version=receipt.opt("version");
    if(!(version instanceof Number)||!"1".equals(version.toString())||!server.equals(receipt.optString("server_id"))
        ||!request.getString("library_id").equals(receipt.optString("library_id"))||!request.getString("path").equals(receipt.optString("path")))
      throw new JSONException("Content save returned a different song or server library. Refresh before continuing.");
    JSONObject preparation=receipt.getJSONObject("preparation"),revision=receipt.getJSONObject("revision");
    if(!request.getJSONObject("expected").getString("source_sha256").equals(preparation.optString("source_sha256"))
        ||!request.getString("next").equals(preparation.opt("content_advisory")))
      throw new JSONException("Content save did not confirm this audio and marking.");
    JSONObject stored=preparation.getJSONObject("_amp_sync");
    // Both copies describe the same committed record, including per-field counters.
    if(!ContentAdvisory.sameJson(stored,revision)||!request.getString("library_id").equals(revision.optString("library_id"))
        ||revision.optString("device_id").isEmpty()||revision.optLong("revision",-1)<1)
      throw new JSONException("Content save revision is invalid. Refresh before continuing.");
    return request.getString("next");
  }
}
