package cloud.gitwide.ampverse;

import android.content.Context;
import android.net.Uri;
import androidx.media3.common.MediaItem;
import androidx.media3.common.MediaMetadata;
import org.json.JSONArray;
import org.json.JSONObject;
import java.io.File;
import java.io.IOException;
import java.nio.file.Files;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.List;

/** Local references stay in place. Only AMP playlist downloads enter managed sync storage. */
final class LibraryStore {
    static final class Snapshot {
        final List<MediaItem> items;
        private final File catalog, legacy;
        private final String expected, legacyDocument;
        String sourceImportStamp(){return String.valueOf(expected)+"\n"+String.valueOf(legacyDocument);}
        private Snapshot(Context context,List<MediaItem> items,String expected,File legacy,String legacyDocument){
            this.catalog=CatalogStore.file(context).getAbsoluteFile();this.items=items;this.expected=expected;this.legacy=legacy;this.legacyDocument=legacyDocument;
        }
    }
    static synchronized List<MediaItem> read(Context context) { return snapshot(context).items; }
    /** Read and its expected publication are one owner snapshot, never a later write-time guess. */
    static synchronized Snapshot snapshot(Context context) {
        List<MediaItem> items = new ArrayList<>();
        File index=legacyIndex(context);
        String packed=CatalogStore.get(context,"library");
        if (!index.exists()&&packed==null) return new Snapshot(context,items,null,null,null);
        String document;
        try {
            document=packed!=null?packed:new String(Files.readAllBytes(index.toPath()), StandardCharsets.UTF_8);
            JSONArray array = new JSONArray(document);
            for (int i = 0; i < array.length(); i++) {
                JSONObject entry = array.getJSONObject(i);
                if(entry.has("uri")) {
                    Uri uri=Uri.parse(entry.getString("uri"));
                    if(!"content".equals(uri.getScheme()))continue;
                    MediaMetadata.Builder metadata=new MediaMetadata.Builder().setTitle(savedTitle(entry,"Audio track")).setArtist(entry.optString("artist")).setAlbumTitle(entry.optString("album"));
                    if(entry.has("preparation"))metadata.setExtras(DjEngine.preparedExtras(entry.getString("preparation")));
                    items.add(new MediaItem.Builder().setMediaId(entry.getString("id")).setUri(uri).setMediaMetadata(metadata.build()).build());
                } else {
                    File file = new File(context.getFilesDir(), entry.getString("file"));
                    if (!file.getCanonicalPath().startsWith(context.getFilesDir().getCanonicalPath() + File.separator)) continue;
                    if (file.isFile()) {
                        MediaItem saved=item(file,savedTitle(entry,file.getName()));
                        MediaMetadata.Builder metadata=saved.mediaMetadata.buildUpon();
                        if(entry.has("artist"))metadata.setArtist(entry.optString("artist"));
                        if(entry.has("album"))metadata.setAlbumTitle(entry.optString("album"));
                        if(saved.mediaMetadata.extras==null&&entry.has("preparation"))metadata.setExtras(DjEngine.preparedExtras(entry.getString("preparation")));
                        items.add(saved.buildUpon().setMediaId(entry.optString("id").isEmpty()?saved.mediaId:entry.optString("id")).setMediaMetadata(metadata.build()).build());
                    }
                }
            }
        } catch (Exception error) { throw new IllegalStateException("Cannot read saved library", error); }
        return new Snapshot(context,items,packed,packed==null?index:null,packed==null?document:null);
    }
    private static File legacyIndex(Context context){
        File preferred=new File(context.getFilesDir(),"ampdj/library.json");
        return preferred.exists()?preferred:new File(context.getFilesDir(),"library.json");
    }
    private static String savedTitle(JSONObject entry,String fallback) {
        String title=entry.optString("title","");return title.trim().isEmpty()?fallback:title;
    }
    private static String title(MediaItem item,String fallback) {
        return item.mediaMetadata.title==null||item.mediaMetadata.title.toString().trim().isEmpty()?fallback:item.mediaMetadata.title.toString();
    }
    static MediaItem reference(Context context,Uri uri,String name,String preparation) {
        String title=name,artist="",album="";
        android.media.MediaMetadataRetriever tags=new android.media.MediaMetadataRetriever();
        try{tags.setDataSource(context,uri);String value=tags.extractMetadata(android.media.MediaMetadataRetriever.METADATA_KEY_TITLE);if(value!=null&&!value.isEmpty())title=value;value=tags.extractMetadata(android.media.MediaMetadataRetriever.METADATA_KEY_ARTIST);if(value!=null)artist=value;value=tags.extractMetadata(android.media.MediaMetadataRetriever.METADATA_KEY_ALBUM);if(value!=null)album=value;}catch(Exception ignored){}finally{try{tags.release();}catch(Exception ignored){}}
        MediaMetadata.Builder metadata=new MediaMetadata.Builder().setTitle(title).setArtist(artist).setAlbumTitle(album);
        if(preparation!=null)metadata.setExtras(DjEngine.preparedExtras(preparation));
        return new MediaItem.Builder().setMediaId("local-"+java.util.UUID.nameUUIDFromBytes(uri.toString().getBytes(StandardCharsets.UTF_8))).setUri(uri).setMediaMetadata(metadata.build()).build();
    }
    static MediaItem item(File file, String title) {
        MediaMetadata.Builder metadata=new MediaMetadata.Builder().setTitle(title).setArtist("Local audio");
        File prep=new File(file.getParentFile().getParentFile(),"ampdj/tracks/"+file.getName()+".json");
        String packedPrep=CatalogStore.get(new File(file.getParentFile().getParentFile(),"ampdj/catalog.ampdb"),"tracks/"+file.getName()+".json");
        if(prep.isFile()||packedPrep!=null)try{android.os.Bundle extras=new android.os.Bundle();extras.putString("amp-preparation",packedPrep!=null?packedPrep:new String(Files.readAllBytes(prep.toPath()),StandardCharsets.UTF_8));metadata.setExtras(extras);}catch(Exception error){throw new IllegalStateException("Cannot read prepared cues",error);}
        return new MediaItem.Builder().setMediaId(file.getName()).setUri(Uri.fromFile(file)).setMediaMetadata(metadata.build()).build();
    }
    static synchronized void write(Context context, Snapshot snapshot, List<MediaItem> items) throws Exception {
        if(snapshot==null||!snapshot.catalog.equals(CatalogStore.file(context).getAbsoluteFile()))throw new IOException("This edit belongs to another Library.");
        JSONArray array = new JSONArray();
        for (MediaItem item : items) {
            if(item.localConfiguration==null)continue;
            Uri uri=item.localConfiguration.uri;
            if("content".equals(uri.getScheme())) {
                JSONObject entry=new JSONObject().put("uri",uri.toString()).put("id",item.mediaId).put("title",title(item,"Audio track")).put("artist",item.mediaMetadata.artist==null?"":item.mediaMetadata.artist).put("album",item.mediaMetadata.albumTitle==null?"":item.mediaMetadata.albumTitle);
                if(item.mediaMetadata.extras!=null&&item.mediaMetadata.extras.containsKey("amp-preparation"))entry.put("preparation",item.mediaMetadata.extras.getString("amp-preparation"));
                array.put(entry);
            }else{
                File file = new File(uri.getPath());
                if(!file.getCanonicalPath().startsWith(new File(context.getFilesDir(),"audio").getCanonicalPath()+File.separator))continue;
                JSONObject entry=new JSONObject().put("file","audio/"+file.getName()).put("id",item.mediaId).put("title",title(item,file.getName()));
                if(item.mediaMetadata.artist!=null)entry.put("artist",item.mediaMetadata.artist);
                if(item.mediaMetadata.albumTitle!=null)entry.put("album",item.mediaMetadata.albumTitle);
                if(item.mediaMetadata.extras!=null&&item.mediaMetadata.extras.containsKey("amp-preparation"))entry.put("preparation",item.mediaMetadata.extras.getString("amp-preparation"));
                array.put(entry);
            }
        }
        publish(context,snapshot,array);
    }
    private static void publish(Context context,Snapshot snapshot,JSONArray array)throws Exception{
        if(snapshot.expected==null){
            File currentLegacy=legacyIndex(context);
            boolean changed=snapshot.legacy==null?currentLegacy.exists():!currentLegacy.equals(snapshot.legacy)||!currentLegacy.isFile()||!snapshot.legacyDocument.equals(new String(Files.readAllBytes(currentLegacy.toPath()),StandardCharsets.UTF_8));
            if(changed)throw new IOException("Library changed while this edit was open. Refresh and try again; newer edits were kept.");
        }
        if(!CatalogStore.putIfUnchanged(snapshot.catalog,"library",snapshot.expected,array.toString()))throw new IOException("Library changed while this edit was open. Refresh and try again; newer edits were kept.");
    }
    /** A field edit belongs to one saved reference and one analyzed recording. */
    static final class ContentEdit {
        private final File catalog;
        private final MediaItem captured;
        private final JSONObject baseline;
        private ContentEdit(Context context,MediaItem item,JSONObject preparation){catalog=CatalogStore.file(context).getAbsoluteFile();captured=item;baseline=preparation;}
        String sourceHash(){return baseline.optString("source_sha256");}
        MediaItem adopt(MediaItem item,String label)throws Exception{
            if(item==null||!captured.mediaId.equals(item.mediaId)||!java.util.Objects.equals(captured.localConfiguration,item.localConfiguration)||!sameReview(baseline,preparation(item)))return null;
            return AdvisoryMediaItem.withManual(item,label);
        }
        void save(Context context,String label)throws Exception{
            synchronized(LibraryStore.class){
                if(!ContentAdvisory.valid(label)||!catalog.equals(CatalogStore.file(context).getAbsoluteFile()))throw new IOException("This marking belongs to another Library.");
                Snapshot current=snapshot(context);
                JSONArray rows=rows(current);JSONObject row=reference(rows,captured);
                JSONObject prepared=new JSONObject(row.optString("preparation","{}"));
                if(!sameReview(baseline,prepared))throw new IOException("This song or its content marking changed. Newer edits were kept; open Mark content again.");
                row.put("preparation",ContentAdvisory.withManual(prepared,label).toString());
                publish(context,current,rows);
            }
        }
    }
    static synchronized ContentEdit captureContent(Context context,MediaItem item)throws Exception{
        if(item==null||item.localConfiguration==null||!"content".equals(item.localConfiguration.uri.getScheme())||PrivateLibraryPlayback.owns(item))throw new IOException("This song is not a local Library reference.");
        JSONObject baseline=preparation(item);
        if(!baseline.optString("source_sha256").matches("[0-9a-f]{64}")||baseline.optBoolean("sync_source_changed"))throw new IOException("Analyse this song before marking its content.");
        JSONObject stored=new JSONObject(reference(rows(snapshot(context)),item).optString("preparation","{}"));
        if(!sameReview(baseline,stored))throw new IOException("This song changed in Library. Reopen it before marking its content.");
        return new ContentEdit(context,item,baseline);
    }
    private static JSONArray rows(Snapshot snapshot)throws Exception{return new JSONArray(snapshot.expected!=null?snapshot.expected:snapshot.legacyDocument!=null?snapshot.legacyDocument:"[]");}
    private static JSONObject reference(JSONArray rows,MediaItem item)throws Exception{
        JSONObject found=null;
        for(int i=0;i<rows.length();i++){
            JSONObject row=rows.getJSONObject(i);
            if(item.mediaId.equals(row.optString("id"))&&item.localConfiguration.uri.toString().equals(row.optString("uri"))){
                if(found!=null)throw new IOException("This song has ambiguous Library references; review them first.");found=row;
            }
        }
        if(found==null)throw new IOException("This song is no longer in this Library.");return found;
    }
    private static JSONObject preparation(MediaItem item)throws Exception{
        return new JSONObject(item.mediaMetadata.extras==null?"{}":item.mediaMetadata.extras.getString("amp-preparation","{}"));
    }
    private static boolean sameReview(JSONObject a,JSONObject b)throws org.json.JSONException{
        return !b.optBoolean("sync_source_changed")&&a.optString("source_sha256").equals(b.optString("source_sha256"))&&ContentAdvisory.sameManual(a,b);
    }
}
