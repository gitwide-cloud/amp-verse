package cloud.gitwide.ampverse;

import android.content.*;
import android.content.pm.*;
import android.view.*;
import android.widget.TextView;
import androidx.lifecycle.Lifecycle;
import androidx.test.core.app.ActivityScenario;
import androidx.test.ext.junit.runners.AndroidJUnit4;
import androidx.test.platform.app.InstrumentationRegistry;
import androidx.test.uiautomator.*;
import org.junit.Test;
import org.junit.runner.RunWith;
import java.io.File;
import static org.junit.Assert.*;

@RunWith(AndroidJUnit4.class)
public final class TvDeviceTest {
    @Test public void tvLauncherAndTouchRequirementsAreDeclared()throws Exception {
        assertEquals(.96,SharedDjLogic.tempoRate(120,1,125,.16),.0001);
        Context context=InstrumentationRegistry.getInstrumentation().getTargetContext();
        Intent launcher=new Intent(Intent.ACTION_MAIN).addCategory(Intent.CATEGORY_LEANBACK_LAUNCHER).setPackage(context.getPackageName());
        assertTrue(context.getPackageManager().queryIntentActivities(launcher,0).stream().anyMatch(info->info.activityInfo.name.equals(TvDeckActivity.class.getName())));
        PackageInfo info=context.getPackageManager().getPackageInfo(context.getPackageName(),PackageManager.GET_CONFIGURATIONS);
        for(FeatureInfo feature:info.reqFeatures)if("android.hardware.touchscreen".equals(feature.name)||"android.hardware.faketouch".equals(feature.name))assertEquals(0,feature.flags&FeatureInfo.FLAG_REQUIRED);
    }
    @Test public void normalAppEntryOpensTelevisionLayout(){
        Context context=InstrumentationRegistry.getInstrumentation().getTargetContext();
        if(!TvDeckActivity.television(context))return;
        UiDevice device=UiDevice.getInstance(InstrumentationRegistry.getInstrumentation());
        context.startActivity(new Intent(context,MainActivity.class).putExtra("module","AMP Library").addFlags(Intent.FLAG_ACTIVITY_NEW_TASK|Intent.FLAG_ACTIVITY_CLEAR_TOP));
        assertTrue(device.wait(Until.hasObject(By.desc("Search saved music")),10000));
    }
    @Test public void backgroundingKeepsPlaybackOwner()throws Exception {
        UiDevice device=UiDevice.getInstance(InstrumentationRegistry.getInstrumentation());
        try(ActivityScenario<TvDeckActivity> scenario=ActivityScenario.launch(TvDeckActivity.class)) {
            assertTrue(device.wait(Until.hasObject(By.text("Open party screen")),10000));
            final String[] owner={""};scenario.onActivity(activity->owner[0]=PlaybackService.owner());
            scenario.moveToState(Lifecycle.State.CREATED);scenario.moveToState(Lifecycle.State.RESUMED);device.waitForIdle();
            scenario.onActivity(activity->assertEquals(owner[0],PlaybackService.owner()));
        }
    }
    @Test public void playlistsExposeLibrarySyncWithoutRemoteOrPlaybackTakeover()throws Exception {
        UiDevice device=UiDevice.getInstance(InstrumentationRegistry.getInstrumentation());
        try(ActivityScenario<TvDeckActivity> scenario=ActivityScenario.launch(TvDeckActivity.class)) {
            final String[] owner={""};
            scenario.onActivity(activity->{
                owner[0]=PlaybackService.owner();
                activity.findViewById(android.R.id.content).findViewWithTag("tv-deck-nav-Playlists").performClick();
            });
            assertTrue(device.wait(Until.hasObject(By.text("Sync now")),10000));
            assertTrue(device.hasObject(By.text("Sync settings")));
            assertTrue(device.hasObject(By.text("Previously saved station albums")));
            scenario.onActivity(activity->assertEquals(owner[0],PlaybackService.owner()));
        }
    }
}
