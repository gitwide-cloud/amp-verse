package cloud.gitwide.ampverse;

import android.content.Intent;
import android.graphics.Rect;
import android.view.*;
import android.widget.*;
import androidx.test.core.app.ActivityScenario;
import androidx.test.platform.app.InstrumentationRegistry;
import androidx.test.uiautomator.*;
import org.junit.Test;
import java.lang.reflect.Field;
import static org.junit.Assert.*;

/** Real Activity round-trip: scrolling must never strand the editor or lose a draft. */
public class LabNavigationDeviceTest {
 private static void set(Object target,String key,Object value)throws Exception{Field f=target.getClass().getDeclaredField(key);f.setAccessible(true);f.set(target,value);}
 private static Object get(Object target,String key)throws Exception{Field f=target.getClass().getDeclaredField(key);f.setAccessible(true);return f.get(target);}
 private static View text(View root,String caption){if(root instanceof TextView&&caption.contentEquals(((TextView)root).getText()))return root;if(root instanceof ViewGroup)for(int i=0;i<((ViewGroup)root).getChildCount();i++){View found=text(((ViewGroup)root).getChildAt(i),caption);if(found!=null)return found;}return null;}
 private static void visible(View view){Rect bounds=new Rect();assertNotNull(view);assertTrue("Navigation must remain visible",view.getGlobalVisibleRect(bounds));assertEquals(view.getHeight(),bounds.height());assertTrue("48dp touch target",view.getHeight()>=48*view.getResources().getDisplayMetrics().density-1);}
 @Test public void scrollAndModuleRoundTripKeepDraftAndNavigation()throws Exception{
  org.junit.Assume.assumeTrue(BuildConfig.EDITION.equals("full"));
  android.content.Context context=InstrumentationRegistry.getInstrumentation().getTargetContext();
  UiDevice device=UiDevice.getInstance(InstrumentationRegistry.getInstrumentation());
  try(ActivityScenario<cloud.gitwide.ampverse.lab.MainActivity> screen=ActivityScenario.launch(new Intent(context,cloud.gitwide.ampverse.lab.MainActivity.class))){
   final Object[] original=new Object[1];
   screen.onActivity(a->{try{original[0]=a;set(a,"duration",69.744);set(a,"start",46.769);set(a,"end",69.744);set(a,"gainDb",3.0);set(a,"name","Lab layout fixture.mp3");((TextView)get(a,"filename")).setText("Lab layout fixture.mp3");float[] peaks=new float[2048];for(int i=0;i<peaks.length;i++)peaks[i]=(float)(.15+.7*Math.abs(Math.sin(i*.17)*Math.cos(i*.027)));set(a,"waveform",peaks);java.lang.reflect.Method refresh=a.getClass().getDeclaredMethod("refresh");refresh.setAccessible(true);refresh.invoke(a);View root=a.getWindow().getDecorView();assertNotNull(text(root,"IMPORT AUDIO"));assertNotNull(text(root,"PLAYER"));assertNotNull(text(root,"TRIM AUDIO"));assertNotNull(text(root,"Local file"));
     boolean edited=(boolean)get(a,"editedPreview");assertNotNull(text(root,edited?"A/B preview · Edited":"A/B preview · Original"));
     ((TextView)get(a,"urlStatus")).setText("Download progress fixture");text(root,"Local file").performClick();assertTrue(((View)get(a,"urlStatus")).isShown());text(root,"YouTube link").performClick();}catch(Exception e){throw new AssertionError(e);}});
   InstrumentationRegistry.getInstrumentation().waitForIdleSync();CardScreenshots.capture("lab-import-player.png");
   screen.onActivity(a->{try{((ScrollView)get(a,"editorScroll")).fullScroll(View.FOCUS_DOWN);}catch(Exception e){throw new AssertionError(e);}});
   InstrumentationRegistry.getInstrumentation().waitForIdleSync();
   screen.onActivity(a->{View root=a.getWindow().getDecorView();visible(root.findViewWithTag("lab-module-menu"));visible(root.findViewWithTag("lab-nav-library"));visible(text(root,"Tools"));root.findViewWithTag("lab-nav-library").performClick();});
   InstrumentationRegistry.getInstrumentation().waitForIdleSync();
   assertTrue("Library navigation should become visible and selected",device.wait(Until.hasObject(By.desc("Open Library").selected(true)),10000));
   InstrumentationRegistry.getInstrumentation().runOnMainSync(()->{
    java.util.Collection<android.app.Activity> resumed=androidx.test.runner.lifecycle.ActivityLifecycleMonitorRegistry.getInstance().getActivitiesInStage(androidx.test.runner.lifecycle.Stage.RESUMED);
    android.app.Activity library=null;for(android.app.Activity active:resumed)if(active instanceof MainActivity)library=active;
    assertNotNull("Core Library Activity should be resumed",library);
    try{assertEquals("AMP Library",get(library,"module"));assertTrue(library.getWindow().getDecorView().findViewWithTag("nav-library").isSelected());}catch(Exception error){throw new AssertionError(error);}
   });
   CardScreenshots.capture("lab-opened-library.png");
   UiObject2 apps=device.wait(Until.findObject(By.desc("More apps and settings")),5000);assertNotNull("Library app switcher",apps);apps.click();
   UiObject2 lab=device.wait(Until.findObject(By.text("AMP Lab")),5000);assertNotNull("Lab destination in actual module menu",lab);lab.click();
   assertTrue("Lab must actually be in front",device.wait(Until.hasObject(By.desc("Switch AMP Verse app. Current app: AMP Lab")),5000));
   InstrumentationRegistry.getInstrumentation().waitForIdleSync();
   screen.onActivity(a->{try{assertTrue("Lab Activity must be resumed",androidx.test.runner.lifecycle.ActivityLifecycleMonitorRegistry.getInstance().getActivitiesInStage(androidx.test.runner.lifecycle.Stage.RESUMED).contains(a));assertSame("Return to existing editor",original[0],a);assertEquals(46.769,(double)get(a,"start"),.0001);assertEquals(69.744,(double)get(a,"end"),.0001);assertEquals(3.0,(double)get(a,"gainDb"),.0001);visible(a.getWindow().getDecorView().findViewWithTag("lab-module-menu"));visible(a.getWindow().getDecorView().findViewWithTag("lab-nav-library"));}catch(Exception e){throw new AssertionError(e);}});
   CardScreenshots.capture("lab-trim-navigation.png");
  }
 }
}
