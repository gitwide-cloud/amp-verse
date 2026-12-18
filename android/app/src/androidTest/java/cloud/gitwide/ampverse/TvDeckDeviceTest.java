package cloud.gitwide.ampverse;

import android.content.*;
import android.view.View;
import androidx.test.core.app.ActivityScenario;
import androidx.test.ext.junit.runners.AndroidJUnit4;
import androidx.test.platform.app.InstrumentationRegistry;
import androidx.test.uiautomator.*;
import org.junit.After;
import org.junit.Test;
import org.junit.runner.RunWith;
import java.io.File;
import static org.junit.Assert.*;

/** The optional Turntable TV layout: switch, menu, Back, and party-screen controls. */
@RunWith(AndroidJUnit4.class)
public final class TvDeckDeviceTest {
    private final Context context=InstrumentationRegistry.getInstrumentation().getTargetContext();
    private final UiDevice device=UiDevice.getInstance(InstrumentationRegistry.getInstrumentation());

    @After public void classicIsTheDefaultAgain(){context.getSharedPreferences("settings",0).edit().remove(TvDeckActivity.LAYOUT_PREF).commit();}

    @Test public void choosingTurntableOpensItFromTheClassicEntry(){
        context.getSharedPreferences("settings",0).edit().putString(TvDeckActivity.LAYOUT_PREF,TvDeckActivity.LAYOUT_TURNTABLE).commit();
        assertTrue(TvDeckActivity.chosen(context));
        context.startActivity(new Intent(context,TvActivity.class).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK|Intent.FLAG_ACTIVITY_CLEAR_TASK));
        assertTrue(device.wait(Until.hasObject(By.text("Open party screen")),10000));
        device.pressBack();
    }

    @Test public void classicStaysTheDefault(){assertFalse(TvDeckActivity.chosen(context));}

    @Test public void dpadReachesEveryPageAndBackReturnsHome()throws Exception {
        try(ActivityScenario<TvDeckActivity> scenario=ActivityScenario.launch(TvDeckActivity.class)){
            assertTrue(device.wait(Until.hasObject(By.text("Open party screen")),10000));
            File folder=new File(context.getExternalFilesDir(null),"tv-tests");folder.mkdirs();
            assertTrue(device.takeScreenshot(new File(folder,"tv-deck-home.png")));
            for(String page:new String[]{"Library","Playlists","Podcasts","Devices","Settings","Home"}){
                scenario.onActivity(activity->{View tab=activity.findViewById(android.R.id.content).findViewWithTag("tv-deck-nav-"+page);assertNotNull(page,tab);assertTrue("Cannot focus "+page,tab.requestFocus());});
                device.pressDPadCenter();device.waitForIdle();
                scenario.onActivity(activity->{assertEquals(page,activity.page());View focus=activity.getCurrentFocus();assertNotNull("No focus on "+page,focus);assertTrue(focus.isShown());});
                if(page.equals("Library"))assertTrue(device.takeScreenshot(new File(folder,"tv-deck-library.png")));
                if(!page.equals("Home")){device.pressBack();device.waitForIdle();scenario.onActivity(activity->assertEquals("Home",activity.page()));}
            }
        }
    }

    @Test public void partyScreenShowsControlsOnOkAndHidesThem()throws Exception {
        try(ActivityScenario<TvDeckActivity> scenario=ActivityScenario.launch(TvDeckActivity.class)){
            assertTrue(device.wait(Until.hasObject(By.text("Open party screen")),10000));
            scenario.onActivity(activity->activity.findViewById(android.R.id.content).findViewWithTag("tv-deck-nav-Now playing").performClick());
            device.waitForIdle();
            scenario.onActivity(activity->assertEquals("Now playing",activity.page()));
            assertFalse(device.hasObject(By.text("Mix style")));
            File folder=new File(context.getExternalFilesDir(null),"tv-tests");folder.mkdirs();
            assertTrue(device.takeScreenshot(new File(folder,"tv-deck-party.png")));
            device.pressDPadCenter();
            assertTrue(device.wait(Until.hasObject(By.text("Mix style")),3000));
            assertTrue(device.wait(Until.gone(By.text("Mix style")),11000));
            device.pressBack();device.waitForIdle();
            scenario.onActivity(activity->assertEquals("Home",activity.page()));
        }
    }
}
