package cloud.gitwide.ampverse;
import android.content.Intent;
import androidx.test.core.app.ActivityScenario;
import androidx.test.platform.app.InstrumentationRegistry;
import androidx.test.uiautomator.*;
import org.junit.Test;
import static org.junit.Assert.*;
/** Library chooser remains a Library task; discovery never requests playback or Cast navigation. */
public class LibraryChooserDeviceTest {
 @Test public void setupSavesThePhoneNameBeforeChoosingMusic() {
  android.content.Context context=InstrumentationRegistry.getInstrumentation().getTargetContext();
  android.content.SharedPreferences identity=context.getSharedPreferences("device-identity",0);
  String prior=identity.getString("name",null),expected=DeviceKey.name(context),id=DeviceKey.id(context);
  UiDevice device=UiDevice.getInstance(InstrumentationRegistry.getInstrumentation());
  try(ActivityScenario<MainActivity> screen=ActivityScenario.launch(MainActivity.class)){
   screen.onActivity(a->FirstRunSetup.show(a,new FirstRunSetup.Actions(){
    public void chooseServer(){fail("Naming does not connect to a server");}
    public void pickPhoneFolder(){fail("Naming does not open music storage");}
    public void openOffline(){fail("Naming does not download a playlist");}
   },true));
   assertTrue(device.wait(Until.hasObject(By.text("Name this phone")),5000));
   UiObject2 input=device.wait(Until.findObject(By.clazz(android.widget.EditText.class.getName())),5000);
   assertNotNull(input);
   assertEquals(expected,input.getText());
   input.setText("Fixture phone");
   UiObject2 next=device.wait(Until.findObject(By.text(java.util.regex.Pattern.compile("(?i)^next$"))),5000);
   assertNotNull(next);
   next.click();
   assertTrue(device.wait(Until.hasObject(By.text("Where is your music?")),5000));
   assertEquals("Fixture phone",DeviceKey.name(context));
   assertEquals(id,DeviceKey.id(context));
  }finally{
   android.content.SharedPreferences.Editor restore=identity.edit();
   if(prior==null)restore.remove("name");else restore.putString("name",prior);
   assertTrue(restore.commit());
  }
 }
 @Test public void songOptionsCannotRemoveOnOpenAndPlayHasAnExplicitTarget()throws Exception{
  android.content.Context context=InstrumentationRegistry.getInstrumentation().getTargetContext();String old=CatalogStore.get(context,"library");java.io.File input=OwnedMixerSettingsDeviceTest.input(context),audio=new java.io.File(context.getFilesDir(),"audio");audio.mkdirs();java.io.File song=java.io.File.createTempFile("qa-library-play-",".wav",audio);java.nio.file.Files.copy(input.toPath(),song.toPath(),java.nio.file.StandardCopyOption.REPLACE_EXISTING);
  androidx.media3.common.MediaItem item=LibraryStore.item(song,"QA playable song");LibraryStore.write(context,LibraryStore.snapshot(context),java.util.Collections.singletonList(item));UiDevice device=UiDevice.getInstance(InstrumentationRegistry.getInstrumentation());
  try(ActivityScenario<MainActivity> screen=ActivityScenario.launch(new Intent(context,MainActivity.class).putExtra("module","AMP Library").putExtra("library_tab","Songs").putExtra("phone-ui",true).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))){
   assertTrue(device.wait(Until.hasObject(By.desc("Song options for QA playable song")),6000));screen.onActivity(a->{assertNotNull(a.findViewById(android.R.id.content).findViewWithTag("library-add-music-toolbar"));assertNotNull(a.findViewById(android.R.id.content).findViewWithTag("library-play-"+item.mediaId));a.findViewById(android.R.id.content).findViewWithTag("library-song-menu-"+item.mediaId).performClick();assertEquals(1,LibraryStore.read(a).size());assertTrue(song.isFile());});
   CardScreenshots.capture("library-song-menu-open.png");assertTrue("Song options must offer labelled removal",device.wait(Until.hasObject(By.text("Remove from library…")),3000));device.findObject(By.text("Remove from library…")).click();CardScreenshots.capture("library-remove-confirmation.png");assertTrue("Removal must offer Keep song before changing data",device.wait(Until.hasObject(By.text(java.util.regex.Pattern.compile("Keep song",java.util.regex.Pattern.CASE_INSENSITIVE))),3000));assertEquals(1,LibraryStore.read(context).size());device.findObject(By.text(java.util.regex.Pattern.compile("Keep song",java.util.regex.Pattern.CASE_INSENSITIVE))).click();
   assertTrue(device.wait(Until.hasObject(By.desc("Play QA playable song")),3000));long connected=android.os.SystemClock.elapsedRealtime()+5000;final boolean[] bound={false};do{screen.onActivity(a->{try{java.lang.reflect.Field field=MainActivity.class.getDeclaredField("player");field.setAccessible(true);bound[0]=field.get(a)!=null;}catch(Exception failure){throw new AssertionError(failure);}});if(!bound[0])Thread.sleep(30);}while(!bound[0]&&android.os.SystemClock.elapsedRealtime()<connected);assertTrue(bound[0]);screen.onActivity(a->a.findViewById(android.R.id.content).findViewWithTag("library-play-"+item.mediaId).performClick());
   long end=android.os.SystemClock.elapsedRealtime()+5000;while(android.os.SystemClock.elapsedRealtime()<end){final boolean[] ready={false};screen.onActivity(a->ready[0]=PlaybackService.player()!=null&&PlaybackService.player().getCurrentMediaItem()!=null&&item.mediaId.equals(PlaybackService.player().getCurrentMediaItem().mediaId));if(ready[0])break;Thread.sleep(30);}
   screen.onActivity(a->{assertEquals("player",PlaybackService.owner());assertEquals(item.mediaId,PlaybackService.player().getCurrentMediaItem().mediaId);assertEquals(1,LibraryStore.read(a).size());assertTrue(song.isFile());});CardScreenshots.capture("library-safe-song-options.png");
  }finally{InstrumentationRegistry.getInstrumentation().runOnMainSync(()->{if(PlaybackService.player()!=null){PlaybackService.player().pause();PlaybackService.player().clearMediaItems();}});CatalogStore.put(context,"library",old==null?"[]":old);song.delete();input.delete();}
 }
 @Test public void libraryChooserDoesNotOpenCastOrChangePlayback()throws Exception{
  android.content.Context context=InstrumentationRegistry.getInstrumentation().getTargetContext();UiDevice device=UiDevice.getInstance(InstrumentationRegistry.getInstrumentation());String[] owner=new String[1];
  try(ActivityScenario<MainActivity> screen=ActivityScenario.launch(new Intent(context,MainActivity.class).putExtra("module","AMP Library").addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))){
   screen.onActivity(a->{owner[0]=PlaybackService.owner();PlaylistSyncUi.chooseServer(a);});
   assertTrue("Native Library chooser must be visible",device.wait(Until.hasObject(By.text("Library servers")),3000));assertTrue("Address fallback stays in Library",device.hasObject(By.text("Add manually")));assertTrue(device.hasObject(By.textContains("Finding devices won't change what's playing")));CardScreenshots.capture("library-server-chooser.png");device.findObject(By.text("Close")).click();
   screen.onActivity(a->{assertEquals(owner[0],PlaybackService.owner());try{java.lang.reflect.Field module=MainActivity.class.getDeclaredField("module");module.setAccessible(true);assertEquals("AMP Library",module.get(a));}catch(Exception e){throw new AssertionError(e);}});
  }
 }
}
