package cloud.gitwide.ampverse;

import android.view.View;
import android.view.ViewGroup;
import android.widget.Button;
import android.widget.TextView;
import androidx.test.core.app.ActivityScenario;
import androidx.test.ext.junit.runners.AndroidJUnit4;
import org.junit.Test;
import org.junit.runner.RunWith;
import static org.junit.Assert.*;

/** Real Activity hierarchy/actions; does not start music, change sources, or enable sync. */
@RunWith(AndroidJUnit4.class)
public final class CardUiDeviceTest {
    private static View tagged(View root,String tag){if(tag.equals(root.getTag()))return root;if(root instanceof ViewGroup){ViewGroup group=(ViewGroup)root;for(int i=0;i<group.getChildCount();i++){View found=tagged(group.getChildAt(i),tag);if(found!=null)return found;}}return null;}
    private static View text(View root,String text){if(root instanceof TextView&&text.contentEquals(((TextView)root).getText()))return root;if(root instanceof ViewGroup){ViewGroup group=(ViewGroup)root;for(int i=0;i<group.getChildCount();i++){View found=text(group.getChildAt(i),text);if(found!=null)return found;}}return null;}
    private static void capture(String name){CardScreenshots.capture(name);}
    private static void awaitService(ActivityScenario<MainActivity> screen){java.util.concurrent.atomic.AtomicBoolean ready=new java.util.concurrent.atomic.AtomicBoolean();for(int n=0;n<100;n++){screen.onActivity(a->ready.set(PlaybackService.dj()!=null));if(ready.get()){androidx.test.platform.app.InstrumentationRegistry.getInstrumentation().waitForIdleSync();return;}android.os.SystemClock.sleep(50);}fail("Playback service did not connect for card navigation test");}
    @Test public void libraryCardsKeepLocalAndServerActionsDistinctWithoutChangingPlayback(){
        try(ActivityScenario<MainActivity> screen=ActivityScenario.launch(MainActivity.class)){
            awaitService(screen);
            screen.onActivity(activity->{String owner=PlaybackService.owner();View root=activity.getWindow().getDecorView();View library=tagged(root,"nav-library");assertNotNull(library);library.performClick();root=activity.getWindow().getDecorView();assertNotNull(text(root,"Add music\nImport songs or folders"));View playlists=text(root,"Playlists");assertNotNull(playlists);playlists.performClick();root=activity.getWindow().getDecorView();assertNotNull(text(root,"Sync now"));assertNotNull(text(root,"Sync settings"));assertNotNull(text(root,"+ Server playlist"));assertNotNull(text(root,"+ Playlist"));assertEquals(owner,PlaybackService.owner());for(String name:new String[]{"player","library","dj","devices"}){View tab=tagged(root,"nav-"+name);assertTrue(tab instanceof Button);assertTrue(tab.getMinimumHeight()>=48*activity.getResources().getDisplayMetrics().density-1);assertNotNull(tab.getContentDescription());}});
            androidx.test.platform.app.InstrumentationRegistry.getInstrumentation().waitForIdleSync();capture("card-library-playlists.png");
        }
    }
    @Test public void focusedDjDeckKeepsSecondarySelectionAndPinnedCrossfader(){
        org.junit.Assume.assumeTrue(BuildConfig.EDITION.equals("full"));
        try(ActivityScenario<MainActivity> screen=ActivityScenario.launch(MainActivity.class)){
            awaitService(screen);
            screen.onActivity(activity->{String owner=PlaybackService.owner();View dj=tagged(activity.getWindow().getDecorView(),"nav-dj");assertNotNull(dj);dj.performClick();assertEquals(owner,PlaybackService.owner());});
            androidx.test.platform.app.InstrumentationRegistry.getInstrumentation().waitForIdleSync();
            screen.onActivity(activity->{View root=activity.getWindow().getDecorView();assertNotNull(PlaybackService.dj());assertNotNull(tagged(root,"deck-select-a"));assertNotNull(tagged(root,"deck-select-b"));assertNotNull(text(root,"Seek & staged"));assertNotNull(text(root,"Deck settings"));assertNotNull(tagged(root,"deck-play-"+PlaybackService.dj().destination));});
            androidx.test.platform.app.InstrumentationRegistry.getInstrumentation().waitForIdleSync();capture("card-dj-focused.png");
        }
    }
    @Test public void devicesCardsKeepDiscoveryAndRemoteSeparateWithoutTakingPlayback(){
        org.junit.Assume.assumeTrue(BuildConfig.EDITION.equals("full"));
        try(ActivityScenario<MainActivity> screen=ActivityScenario.launch(MainActivity.class)){
            awaitService(screen);
            screen.onActivity(activity->{String owner=PlaybackService.owner();View root=activity.getWindow().getDecorView();tagged(root,"nav-devices").performClick();root=activity.getWindow().getDecorView();tagged(root,"nav-cast").performClick();root=activity.getWindow().getDecorView();for(String title:new String[]{"NOW PLAYING","Discover","Quick Actions","Nearby AMP servers","Cast this phone","Offline","Saved Playlists"})assertNotNull(title,text(root,title));assertNull(text(root,"Internet radio"));assertNull(text(root,"Stations"));assertNull(text(root,"Start host station"));assertNull(text(root,"Choose independent Smart Radio playlist…"));assertNull(text(root,"Smart Radio · choose playlist  ▶"));View listen=text(root,"▶ Listen");assertNotNull(listen);assertFalse("Disconnected server cannot start listening",listen.isEnabled());assertEquals(owner,PlaybackService.owner());text(root,"Remote").performClick();root=activity.getWindow().getDecorView();assertNotNull(text(root,"Remote control"));assertNotNull(tagged(root,"nav-devices"));assertEquals(owner,PlaybackService.owner());});
            androidx.test.platform.app.InstrumentationRegistry.getInstrumentation().waitForIdleSync();capture("card-devices-remote.png");
        }
    }

    @Test public void djCastButtonOffersPhoneMasterReceiversWithoutChangingPlayback(){
        try(ActivityScenario<MainActivity> screen=ActivityScenario.launch(MainActivity.class)){
            awaitService(screen);screen.onActivity(activity->{String owner=PlaybackService.owner();tagged(activity.getWindow().getDecorView(),"nav-dj").performClick();View cast=tagged(activity.getWindow().getDecorView(),"cast-phone-master");assertNotNull("DJ must expose Cast directly, not an Audio settings detour",cast);cast.performClick();assertEquals(owner,PlaybackService.owner());});
            androidx.test.uiautomator.UiDevice device=androidx.test.uiautomator.UiDevice.getInstance(androidx.test.platform.app.InstrumentationRegistry.getInstrumentation());
            for(String label:new String[]{"Cast your audio","Google Cast","DLNA speakers & TVs","AMP Verse receivers"})assertTrue("Missing destination: "+label,device.wait(androidx.test.uiautomator.Until.hasObject(androidx.test.uiautomator.By.text(label)),2000));
            capture("phone-cast-picker.png");device.pressBack();
            screen.onActivity(activity->{
                String owner=PlaybackService.owner();
                tagged(activity.getWindow().getDecorView(),"nav-devices").performClick();
                tagged(activity.getWindow().getDecorView(),"nav-cast").performClick();
                View cast=text(activity.getWindow().getDecorView(),"Cast this phone");
                assertNotNull(cast);
                cast.performClick();
                assertEquals(owner,PlaybackService.owner());
            });
            assertTrue(device.wait(androidx.test.uiautomator.Until.hasObject(
                    androidx.test.uiautomator.By.text("Cast your audio")),2000));
            device.pressBack();
        }
    }
}
