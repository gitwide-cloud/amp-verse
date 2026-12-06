package cloud.gitwide.ampverse;

import java.nio.charset.StandardCharsets;
import org.json.*;

/** Field-only Library review. A save receipt never replaces a loaded preparation. */
final class ContentReviewProtocol {
  private ContentReviewProtocol(){}
  private static final java.util.concurrent.ExecutorService REVIEWS=new java.util.concurrent.ThreadPoolExecutor(0,1,30,java.util.concurrent.TimeUnit.SECONDS,new java.util.concurrent.SynchronousQueue<>());
  /** Library and DJ share one bounded save lane, not competing background queues. */
  static java.util.concurrent.Future<?> submit(Runnable work){return REVIEWS.submit(work);}
  abstract static class Review {
    abstract SavedReview save(String next)throws Exception;
    abstract androidx.media3.common.MediaItem adopt(androidx.media3.common.MediaItem item,String confirmed)throws Exception;
    abstract String destination();
    void refreshSession(SavedReview saved)throws Exception{}
  }
  static Review capture(android.content.Context context,androidx.media3.common.MediaItem item)throws Exception{
    return PrivateLibraryPlayback.owns(item)?new StreamReview(item):new LocalReview(context,item);
  }
  private static final class LocalReview extends Review {
    private final android.content.Context context;
    private final androidx.media3.common.MediaItem captured;
    private final LibraryStore.ContentEdit edit;
    LocalReview(android.content.Context context,androidx.media3.common.MediaItem item)throws Exception{
      this.context=context;captured=item;edit=LibraryStore.captureContent(context,item);
    }
    String destination(){return "in the phone Library";}
    SavedReview save(String next)throws Exception{
      java.security.MessageDigest digest=java.security.MessageDigest.getInstance("SHA-256");
      try(java.io.InputStream input=context.getContentResolver().openInputStream(captured.localConfiguration.uri)){
        if(input==null)throw new java.io.IOException("This song is unavailable.");
        byte[] buffer=new byte[65536];int count;
        while((count=input.read(buffer))!=-1){if(Thread.currentThread().isInterrupted())throw new java.io.InterruptedIOException("Marking cancelled");digest.update(buffer,0,count);}
      }
      StringBuilder hash=new StringBuilder();for(byte value:digest.digest())hash.append(String.format(java.util.Locale.ROOT,"%02x",value&255));
      if(!edit.sourceHash().equals(hash.toString()))throw new java.io.IOException("The audio changed since analysis. Analyse it again before marking its content.");
      edit.save(context,next);return new SavedReview(this,next);
    }
    androidx.media3.common.MediaItem adopt(androidx.media3.common.MediaItem item,String confirmed)throws Exception{return edit.adopt(item,confirmed);}
  }
  /** Captured from the existing private-stream session; no separate server registry. */
  static final class StreamReview extends Review {
    private final PrivateLibraryPlayback.Binding binding;
    private final androidx.media3.common.MediaItem captured;
    private final String library,path;
    private final JSONObject baseline;
    StreamReview(androidx.media3.common.MediaItem item)throws Exception{
      binding=PrivateLibraryPlayback.binding(item);
      if(binding==null)throw new IllegalArgumentException("This song has no active server-library session.");
      JSONObject reference=PrivateLibraryPlayback.reference(item);
      if(reference==null)throw new IllegalArgumentException("This song has no server-library reference.");
      captured=item;
      library=reference.getString("library_id");path=reference.getString("relative_path");
      baseline=rawPreparation(item);
      if(baseline.optBoolean("sync_source_changed"))throw new IllegalArgumentException("Refresh this song's preparation before marking its content.");
      request(library,path,baseline,"Unknown"); // Validate identity before presenting a save action.
    }
    SavedReview save(String next)throws Exception{
      String confirmed=ContentReviewProtocol.save(new CastClient(binding.base,binding.password),binding.server,library,path,baseline,next);
      return new SavedReview(this,confirmed);
    }
    /** Null means another source/review won; it never requests a reload or adopts fresh cues. */
    androidx.media3.common.MediaItem adopt(androidx.media3.common.MediaItem item,String confirmed)throws Exception{
      if(item==null||!captured.mediaId.equals(item.mediaId)||!java.util.Objects.equals(captured.localConfiguration,item.localConfiguration)
          ||PrivateLibraryPlayback.binding(item)!=binding)return null;
      JSONObject current=rawPreparation(item);
      if(current.optBoolean("sync_source_changed")||!baseline.getString("source_sha256").equals(current.opt("source_sha256"))
          ||!ContentAdvisory.sameManual(baseline,current)
          )return null;
      return AdvisoryMediaItem.withManual(item,confirmed);
    }
    String destination(){return "on the server";}
    void refreshSession(SavedReview saved)throws Exception{
      synchronized(PrivateLibraryPlayback.class){
        for(int i=0;i<binding.items.size();i++){
          androidx.media3.common.MediaItem changed=saved.adopt(binding.items.get(i));
          if(changed!=null)binding.items.set(i,changed);
        }
      }
    }
    private static JSONObject rawPreparation(androidx.media3.common.MediaItem item)throws JSONException{
      if(item.mediaMetadata.extras==null)throw new JSONException("Analyse this song before marking its content.");
      String packed=item.mediaMetadata.extras.getString("amp-preparation");
      if(packed==null)throw new JSONException("Analyse this song before marking its content.");
      return new JSONObject(packed);
    }
  }
  /** Only a confirmed owner save can create this metadata-only completion. */
  static final class SavedReview {
    private final Review request;
    final String label;
    private SavedReview(Review request,String label){this.request=request;this.label=label;}
    String destination(){return request.destination();}
    androidx.media3.common.MediaItem adopt(androidx.media3.common.MediaItem item)throws Exception{return request.adopt(item,label);}
    void refreshSession()throws Exception{
      request.refreshSession(this);
    }
  }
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
    if(!SyncMerge.same(stored,revision)||!request.getString("library_id").equals(revision.optString("library_id"))
        ||revision.optString("device_id").isEmpty()||revision.optLong("revision",-1)<1)
      throw new JSONException("Content save revision is invalid. Refresh before continuing.");
    return request.getString("next");
  }
}
