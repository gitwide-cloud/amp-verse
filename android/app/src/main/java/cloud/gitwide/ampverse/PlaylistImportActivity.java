package cloud.gitwide.ampverse;
import android.app.*;
import android.content.*;
import android.net.Uri;
import android.os.Bundle;
import android.widget.*;
import androidx.media3.common.MediaItem;
import org.json.*;
import java.util.*;
/** Explicit, signature-scoped import or completion. Never starts playback. */
public final class PlaylistImportActivity extends Activity {
 final java.util.concurrent.ExecutorService work=java.util.concurrent.Executors.newSingleThreadExecutor();boolean closed;String baseline;JSONObject metadata;
 @Override public void onCreate(Bundle saved){super.onCreate(saved);if("cloud.gitwide.ampverse.FILL_PLAYLIST_POSITION".equals(getIntent().getAction())){fill();return;}
  try{String packed=getIntent().getStringExtra("playlist");if(packed==null||packed.getBytes(java.nio.charset.StandardCharsets.UTF_8).length>250000)throw new IllegalArgumentException("Playlist details are missing or too large");metadata=new JSONObject(packed);PhoneSourcePlaylists.validate(metadata);}
  catch(Exception e){fail(e);return;}
  LinearLayout body=new LinearLayout(this);body.setOrientation(LinearLayout.VERTICAL);body.setPadding(20,20,20,30);android.widget.ScrollView scroll=new android.widget.ScrollView(this);scroll.addView(body);scroll.setFitsSystemWindows(true);setContentView(scroll);
  TextView title=new TextView(this);title.setText("Import playlist into Library");title.setTextSize(24);body.addView(title);EditText name=new EditText(this);name.setSingleLine(true);name.setText(metadata.optString("title","Imported playlist"));body.addView(name);TextView status=new TextView(this);status.setText("Matching Library songs…");body.addView(status);LinearLayout rows=new LinearLayout(this);rows.setOrientation(LinearLayout.VERTICAL);body.addView(rows);Button save=new Button(this);save.setAllCaps(false);save.setText("Create playlist — keep missing positions");save.setEnabled(false);body.addView(save);Button cancel=new Button(this);cancel.setText("Cancel");cancel.setAllCaps(false);cancel.setOnClickListener(v->finish());body.addView(cancel);
  work.execute(()->{try{LibraryStore.Snapshot library=LibraryStore.snapshot(this);baseline=PhoneSourcePlaylists.stamp(library);JSONArray matched=PhoneSourcePlaylists.preview(metadata,library.items);runOnUiThread(()->{if(closed)return;int missing=0;for(int i=0;i<matched.length();i++){JSONObject row=matched.optJSONObject(i);boolean absent=row.optString("media_id").isEmpty();if(absent)missing++;TextView text=new TextView(this);text.setText((i+1)+". "+row.optString("artist")+" - "+PhoneSourcePlaylists.qualified(row.optString("title"),row.optString("version"))+" · "+(absent?"Missing — position kept":"In Library"));text.setTextColor(absent?0xffff5252:0xff3ddc84);text.setPadding(0,8,0,8);rows.addView(text);}status.setText(matched.length()+" positions · "+missing+" missing");save.setEnabled(true);});}catch(Exception e){runOnUiThread(()->fail(e));}});
  save.setOnClickListener(v->{save.setEnabled(false);final String value=name.getText().toString();work.execute(()->{try{JSONObject list=PhoneSourcePlaylists.create(this,metadata,value,baseline);runOnUiThread(()->{setResult(RESULT_OK,new Intent().putExtra("import_id",list.optJSONObject(PhoneSourcePlaylists.FIELD).optString("id")));finish();});}catch(Exception e){runOnUiThread(()->{status.setText(e.getMessage());save.setEnabled(true);});}});});
 }
 void fill(){Uri uri=getIntent().getData();String importId=getIntent().getStringExtra("import_id"),rowId=getIntent().getStringExtra("row_id");if(uri==null||!"content".equals(uri.getScheme())||importId==null||rowId==null||importId.length()>128||rowId.length()>128){fail(new IllegalArgumentException("Invalid playlist completion"));return;}
  try{getContentResolver().takePersistableUriPermission(uri,Intent.FLAG_GRANT_READ_URI_PERMISSION);}catch(Exception e){fail(new IllegalStateException("Choose the saved file in Library to grant lasting access"));return;}
  work.execute(()->{try{String name="Downloaded audio";try(android.database.Cursor cursor=getContentResolver().query(uri,new String[]{android.provider.OpenableColumns.DISPLAY_NAME},null,null,null)){if(cursor!=null&&cursor.moveToFirst())name=cursor.getString(0);}MediaItem item=LibraryStore.reference(this,uri,name,null);
    synchronized(LibraryStore.class){LibraryStore.Snapshot snapshot=LibraryStore.snapshot(this);List<MediaItem> items=new ArrayList<>(snapshot.items);if(items.stream().noneMatch(s->s.mediaId.equals(item.mediaId))){items.add(item);LibraryStore.write(this,snapshot,items);}}
    PhoneSourcePlaylists.fill(this,importId,rowId,item);PhoneSourcePlaylists.reconcile(this);runOnUiThread(()->{setResult(RESULT_OK);finish();});
   }catch(Exception e){runOnUiThread(()->fail(e));}});
 }
 void fail(Exception error){if(closed)return;setResult(RESULT_CANCELED,new Intent().putExtra("error",error.getMessage()));Toast.makeText(this,error.getMessage(),Toast.LENGTH_LONG).show();finish();}
 @Override protected void onDestroy(){closed=true;work.shutdown();super.onDestroy();}
}
