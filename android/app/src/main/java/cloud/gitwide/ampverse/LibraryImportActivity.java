package cloud.gitwide.ampverse;
import android.app.Activity;
import android.content.*;
import android.net.Uri;
import android.os.Bundle;
import android.widget.Toast;
import androidx.media3.common.MediaItem;
import java.util.*;
/** Explicit download handoff. Stores the original URI; never copies or moves audio. */
public final class LibraryImportActivity extends Activity {
 @Override public void onCreate(Bundle saved){super.onCreate(saved);final Uri uri=getIntent().getData();
  if(!"cloud.gitwide.ampverse.ADD_TO_LIBRARY".equals(getIntent().getAction())||uri==null||!"content".equals(uri.getScheme())){finish();return;}
  try{getContentResolver().takePersistableUriPermission(uri,Intent.FLAG_GRANT_READ_URI_PERMISSION);}catch(SecurityException e){Toast.makeText(this,"Choose the saved audio in Library to grant lasting file access.",Toast.LENGTH_LONG).show();finish();return;}
  java.util.concurrent.ExecutorService worker=java.util.concurrent.Executors.newSingleThreadExecutor();
  worker.execute(()->{String message;
   try{String name="Downloaded audio";try(android.database.Cursor c=getContentResolver().query(uri,new String[]{android.provider.OpenableColumns.DISPLAY_NAME},null,null,null)){if(c!=null&&c.moveToFirst())name=c.getString(0);}
    MediaItem item=LibraryStore.reference(this,uri,name,null);
    synchronized(LibraryStore.class){LibraryStore.Snapshot snapshot=LibraryStore.snapshot(this);List<MediaItem> items=snapshot.items;boolean exists=false;for(MediaItem old:items)if(old.mediaId.equals(item.mediaId))exists=true;if(!exists){items.add(item);LibraryStore.write(this,snapshot,items);}}
    PhoneSourcePlaylists.reconcile(this);
    message="Added source reference and read embedded metadata. Local DJ analysis is not yet available on Android.";
   }catch(Exception e){message="Cannot add audio: "+e.getMessage();}
   final String result=message;runOnUiThread(()->{Toast.makeText(this,result,Toast.LENGTH_LONG).show();startActivity(new Intent(this,MainActivity.class).putExtra("module","AMP Library").putExtra("library_tab","Songs").addFlags(Intent.FLAG_ACTIVITY_CLEAR_TOP|Intent.FLAG_ACTIVITY_SINGLE_TOP));finish();});worker.shutdown();
  });
 }
}
