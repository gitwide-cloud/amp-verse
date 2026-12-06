package cloud.gitwide.ampverse.lab;

import android.app.Activity;
import android.content.*;
import android.net.Uri;
import android.os.Bundle;

/** URI-granted handoff only; the editor retains its existing unsaved-edit protections. */
public final class LabImportActivity extends Activity {
 @Override public void onCreate(Bundle saved){super.onCreate(saved);Uri uri=getIntent().getData();
  if(!"cloud.gitwide.ampverse.OPEN_IN_LAB".equals(getIntent().getAction())||uri==null||!"content".equals(uri.getScheme())){finish();return;}
  Intent editor=new Intent(this,MainActivity.class).setData(uri).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION|Intent.FLAG_ACTIVITY_REORDER_TO_FRONT|Intent.FLAG_ACTIVITY_SINGLE_TOP);editor.setClipData(ClipData.newRawUri("Downloaded audio",uri));startActivity(editor);finish();
 }
}
