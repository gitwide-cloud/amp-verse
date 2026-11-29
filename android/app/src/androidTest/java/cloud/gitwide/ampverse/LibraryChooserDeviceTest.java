package cloud.gitwide.ampverse;
import android.content.Intent;
import androidx.test.core.app.ActivityScenario;
import androidx.test.platform.app.InstrumentationRegistry;
import androidx.test.uiautomator.*;
import org.junit.Test;
import static org.junit.Assert.*;
/** Library chooser remains a Library task; discovery never requests playback or Cast navigation. */
public class LibraryChooserDeviceTest {
 @Test public void libraryChooserDoesNotOpenCastOrChangePlayback()throws Exception{
  android.content.Context context=InstrumentationRegistry.getInstrumentation().getTargetContext();UiDevice device=UiDevice.getInstance(InstrumentationRegistry.getInstrumentation());String[] owner=new String[1];
  try(ActivityScenario<MainActivity> screen=ActivityScenario.launch(new Intent(context,MainActivity.class).putExtra("module","AMP Library").addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))){
   screen.onActivity(a->{owner[0]=PlaybackService.owner();PlaylistSyncUi.chooseServer(a);});
   assertTrue("Native Library chooser must be visible",device.wait(Until.hasObject(By.text("Library servers")),3000));assertTrue("Address fallback stays in Library",device.hasObject(By.text("Connect by address")));assertTrue(device.hasObject(By.textContains("Discovery does not join a station or change audio")));CardScreenshots.capture("library-server-chooser.png");device.findObject(By.text("Close")).click();
   screen.onActivity(a->{assertEquals(owner[0],PlaybackService.owner());try{java.lang.reflect.Field module=MainActivity.class.getDeclaredField("module");module.setAccessible(true);assertEquals("AMP Library",module.get(a));}catch(Exception e){throw new AssertionError(e);}});
  }
 }
}
