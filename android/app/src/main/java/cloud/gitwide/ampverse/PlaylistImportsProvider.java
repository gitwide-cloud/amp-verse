package cloud.gitwide.ampverse;
import android.content.*;
import android.database.*;
import android.net.Uri;
import org.json.*;
/** Signature-scoped receipts only; never exposes music locations or account access. */
public final class PlaylistImportsProvider extends ContentProvider {
 static final Uri URI=Uri.parse("content://cloud.gitwide.ampverse.playlist.imports/receipts");
 public boolean onCreate(){return true;}
 public Cursor query(Uri uri,String[] projection,String selection,String[] args,String order){if(!"/receipts".equals(uri.getPath()))throw new IllegalArgumentException("Unknown receipt route");MatrixCursor out=new MatrixCursor(new String[]{"import_id","row_id","filled","paused"});try{synchronized(PhonePlaylists.class){JSONArray lists=PhonePlaylists.local(getContext());for(int n=0;n<lists.length();n++){JSONObject source=lists.getJSONObject(n).optJSONObject(PhoneSourcePlaylists.FIELD);if(source==null||!source.optString("id").equals(uri.getQueryParameter("import_id")))continue;JSONArray rows=source.getJSONArray("entries");for(int i=0;i<rows.length();i++){JSONObject row=rows.getJSONObject(i);out.addRow(new Object[]{source.getString("id"),row.getString("id"),row.optString("media_id").isEmpty()?0:1,source.optBoolean("auto_fill")?0:1});}}}out.setNotificationUri(getContext().getContentResolver(),URI);return out;}catch(Exception e){out.close();throw new IllegalStateException("Playlist import receipts unavailable",e);}}
 public String getType(Uri u){return "vnd.android.cursor.dir/vnd.amp.playlist-imports";}public Uri insert(Uri u,ContentValues v){throw new UnsupportedOperationException("Read only");}public int update(Uri u,ContentValues v,String s,String[] a){throw new UnsupportedOperationException("Read only");}public int delete(Uri u,String s,String[] a){throw new UnsupportedOperationException("Read only");}
}
