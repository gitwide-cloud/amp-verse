package cloud.gitwide.ampverse;
import android.content.*;
import android.database.*;
import android.net.Uri;
import org.json.*;
import java.util.*;
/** Read-only saved names. No decoder, analysis, playback, or library mutation. */
public final class LibraryNamesProvider extends ContentProvider {
 public static final Uri URI=Uri.parse("content://cloud.gitwide.ampverse.library.names/names");
 private static List<String[]> cached;
 private static String revision="";
 public boolean onCreate(){return true;}
 static synchronized void changed(Context context){cached=null;context.getContentResolver().notifyChange(URI,null);}
 private synchronized void load(){synchronized(LibraryNamesProvider.class){if(cached!=null)return;try{
  String packed=CatalogStore.get(getContext(),"library");
  if(packed==null){java.io.File file=new java.io.File(getContext().getFilesDir(),"ampdj/library.json");if(!file.isFile())file=new java.io.File(getContext().getFilesDir(),"library.json");packed=file.isFile()?new String(java.nio.file.Files.readAllBytes(file.toPath()),java.nio.charset.StandardCharsets.UTF_8):"[]";}
  JSONArray array=new JSONArray(packed);List<String[]> rows=new ArrayList<>();
  for(int n=0;n<array.length();n++){JSONObject item=array.getJSONObject(n);String location=item.optString("file",item.optString("uri"));String path=Uri.parse(location).getLastPathSegment();String artist=item.optString("artist"),title=item.optString("title");if("Local audio".equalsIgnoreCase(artist))artist="";if("Audio track".equalsIgnoreCase(title))title="";rows.add(new String[]{artist,title,item.optString("version"),path==null?"":path});}
  cached=rows;revision=Long.toString(System.nanoTime());
 }catch(Exception e){throw new IllegalStateException("Library names unavailable",e);}}}
 @Override public Cursor query(Uri uri,String[] projection,String selection,String[] args,String sort){
  if(!"/names".equals(uri.getPath()))throw new IllegalArgumentException("Unknown name snapshot");load();
  int offset=0;try{offset=Integer.parseInt(uri.getQueryParameter("offset"));}catch(NumberFormatException ignored){}
  offset=Math.max(0,offset);MatrixCursor cursor=new MatrixCursor(new String[]{"artist","title","version","filename","revision","total"});
  synchronized(LibraryNamesProvider.class){for(int n=offset;n<Math.min(cached.size(),offset+200);n++){String[] row=cached.get(n);cursor.addRow(new Object[]{row[0],row[1],row[2],row[3],revision,cached.size()});}}
  cursor.setNotificationUri(getContext().getContentResolver(),URI);return cursor;
 }
 public String getType(Uri u){return "vnd.android.cursor.dir/vnd.amp.library-names";}
 public Uri insert(Uri u,ContentValues v){throw new UnsupportedOperationException("Read-only names");}
 public int update(Uri u,ContentValues v,String s,String[] a){throw new UnsupportedOperationException("Read-only names");}
 public int delete(Uri u,String s,String[] a){throw new UnsupportedOperationException("Read-only names");}
}
