package cloud.gitwide.ampverse;

import android.content.Intent;
import android.content.pm.PackageInfo;
import android.content.res.Configuration;
import android.graphics.drawable.GradientDrawable;
import android.view.*;
import android.widget.*;
import androidx.test.core.app.ActivityScenario;
import androidx.test.platform.app.InstrumentationRegistry;
import androidx.core.graphics.ColorUtils;
import org.json.JSONObject;
import org.junit.Test;
import static org.junit.Assert.*;

public class ModuleBadgesDeviceTest {
 @Test public void separatelyVersionedDownloaderAppearsAndOpensFromAddonsAndLab()throws Exception{
  android.content.Context context=InstrumentationRegistry.getInstrumentation().getTargetContext();
  assertFalse("Downloader is a separate app even in Full",Modules.embedded("downloader"));
  PackageInfo installed=Modules.installed(context,"downloader");assertEquals(7,installed.getLongVersionCode());assertEquals("0.1.7",installed.versionName);
  androidx.test.uiautomator.UiDevice device=androidx.test.uiautomator.UiDevice.getInstance(InstrumentationRegistry.getInstrumentation());
  try(ActivityScenario<MainActivity> screen=ActivityScenario.launch(new Intent(context,MainActivity.class).putExtra("module","AMP Library"))){
   screen.onActivity(a->{ModuleManager manager=new ModuleManager(a,false);assertNotNull(manager.findViewWithTag("addon-card-downloader"));assertEquals(ModuleInstallState.INSTALLED,manager.state(null,installed,false));assertTrue(manager.findViewWithTag("addon-action-downloader").performClick());});
   assertTrue("Add-ons opens the actual Downloader",device.wait(androidx.test.uiautomator.Until.hasObject(androidx.test.uiautomator.By.pkg("cloud.gitwide.ampverse.downloader")),5000));
   assertTrue(device.hasObject(androidx.test.uiautomator.By.text("Audio link")));assertTrue("ZIP import is available", device.wait(androidx.test.uiautomator.Until.hasObject(androidx.test.uiautomator.By.text("Import provider ZIP\u2026")),5000));CardScreenshots.capture("android-downloader-open.png");device.pressBack();InstrumentationRegistry.getInstrumentation().waitForIdleSync();
   screen.onActivity(DownloadAddons::open);
   device.wait(androidx.test.uiautomator.Until.findObject(androidx.test.uiautomator.By.text("AMP Downloader")),3000).click();
   assertTrue("Lab opens the same Downloader",device.wait(androidx.test.uiautomator.Until.hasObject(androidx.test.uiautomator.By.pkg("cloud.gitwide.ampverse.downloader")),5000));device.pressBack();
   screen.onActivity(a->{try{int[] starts={0};ModuleManager manager=new ModuleManager(a,false,new Modules.UpdateActions(){public void core(){fail("Downloader must not update the core");}public void module(String id){assertEquals("downloader",id);starts[0]++;}});JSONObject available=new JSONObject().put("api",1).put("min_core",92).put("min_sdk",28).put("version_code",8);assertEquals(ModuleInstallState.UPDATE_AVAILABLE,manager.state(available,installed,false));manager.rows.removeAllViews();manager.addCard("downloader",available,null,false);assertEquals(ModuleInstallState.AVAILABLE,manager.state(available,null,false));assertTrue(manager.findViewWithTag("addon-action-downloader").performClick());assertEquals("Discover action dispatches module download",1,starts[0]);manager.rows.removeAllViews();manager.addCard("downloader",available,installed,false);assertTrue(manager.findViewWithTag("addon-card-downloader").performClick());assertEquals("Update card dispatches module update",2,starts[0]);}catch(Exception error){throw new AssertionError(error);}});
  }
 }
 @Test public void cardAndBadgePerformDifferentUpdateActionsAndInstalledExpandsDetails()throws Exception{
  android.content.Context context=InstrumentationRegistry.getInstrumentation().getTargetContext();final ModuleManager[] manager=new ModuleManager[1];int[] starts={0};androidx.test.uiautomator.UiDevice device=androidx.test.uiautomator.UiDevice.getInstance(InstrumentationRegistry.getInstrumentation());
  try(ActivityScenario<MainActivity> screen=ActivityScenario.launch(new Intent(context,MainActivity.class).putExtra("module","AMP Library"))){
   screen.onActivity(a->{try{manager[0]=new ModuleManager(a,false,new Modules.UpdateActions(){public void core(){starts[0]++;}public void module(String id){throw new AssertionError("Included DJ must update its core");}});JSONObject newer=entry().put("version_code",BuildConfig.VERSION_CODE+1L).put("version","Fixture next").put("size",1024).put("release_notes","Fixture changes");manager[0].catalog=new JSONObject().put("android",new JSONObject().put("dj",newer));android.widget.ScrollView scroll=new android.widget.ScrollView(a);scroll.addView(manager[0]);a.setContentView(scroll);manager[0].draw();manager[0].findViewWithTag("addon-status-dj").performClick();}catch(Exception error){throw new AssertionError(error);}});
   assertTrue(device.wait(androidx.test.uiautomator.Until.hasObject(androidx.test.uiautomator.By.text(java.util.regex.Pattern.compile("(?i)Update now"))),3000));assertEquals(0,starts[0]);device.findObject(androidx.test.uiautomator.By.text(java.util.regex.Pattern.compile("(?i)Cancel"))).click();assertEquals(0,starts[0]);
   screen.onActivity(a->manager[0].findViewWithTag("addon-card-dj").performClick());assertEquals(1,starts[0]);
   screen.onActivity(a->manager[0].findViewWithTag("addon-status-dj").performClick());assertTrue(device.wait(androidx.test.uiautomator.Until.hasObject(androidx.test.uiautomator.By.text(java.util.regex.Pattern.compile("(?i)Update now"))),3000));device.findObject(androidx.test.uiautomator.By.text(java.util.regex.Pattern.compile("(?i)Update now"))).click();InstrumentationRegistry.getInstrumentation().waitForIdleSync();assertEquals(2,starts[0]);
   screen.onActivity(a->{try{manager[0].catalog=new JSONObject().put("android",new JSONObject().put("dj",entry()));manager[0].draw();manager[0].findViewWithTag("addon-status-dj").performClick();ViewGroup card=manager[0].findViewWithTag("addon-card-dj");assertTrue("Installed expands real actions in the card",countButtons(card)>=4);assertEquals(2,starts[0]);}catch(Exception error){throw new AssertionError(error);}});CardScreenshots.capture("addon-installed-expanded.png");
  }
 }
 @Test public void updateAllQueueSurvivesRecreationAndNeverStartsTheSamePendingInstallerTwice()throws Exception{
  android.content.Context context=InstrumentationRegistry.getInstrumentation().getTargetContext();android.content.SharedPreferences prefs=context.getSharedPreferences("modules",0);String previous=prefs.getString("update-all",null);assertTrue(prefs.edit().remove("update-all").commit());java.util.List<String> starts=new java.util.ArrayList<>();
  try(ActivityScenario<MainActivity> screen=ActivityScenario.launch(new Intent(context,MainActivity.class))){try{screen.onActivity(a->{try{
   Modules.UpdateActions actions=new Modules.UpdateActions(){public void core(){starts.add("core");}public void module(String id){starts.add(id);}};
   org.json.JSONArray targets=new org.json.JSONArray().put(new JSONObject().put("id","core").put("version_code",BuildConfig.VERSION_CODE)).put(new JSONObject().put("id","lab").put("version_code",Long.MAX_VALUE));Modules.queueUpdates(a,targets,actions);assertEquals(java.util.Collections.singletonList("lab"),starts);
   String saved=prefs.getString("update-all","");assertTrue(new org.json.JSONArray(saved).getJSONObject(0).getBoolean("started"));Modules.queueUpdates(a,targets,actions);Modules.advanceUpdates(a,actions);assertEquals(1,starts.size());assertEquals(saved,prefs.getString("update-all",""));
   try{Modules.queueUpdates(a,new org.json.JSONArray().put(new JSONObject().put("id","unknown").put("version_code",1)),actions);fail("Unknown add-on");}catch(java.io.IOException expected){}assertEquals(saved,prefs.getString("update-all",""));
  }catch(Exception error){throw new AssertionError(error);}});screen.recreate();screen.onActivity(a->{try{Modules.advanceUpdates(a,new Modules.UpdateActions(){public void core(){starts.add("core");}public void module(String id){starts.add(id);}});assertEquals(1,starts.size());}catch(Exception error){throw new AssertionError(error);}});}finally{android.content.SharedPreferences.Editor restore=prefs.edit();if(previous==null)restore.remove("update-all");else restore.putString("update-all",previous);assertTrue(restore.commit());}}
 }
 private static JSONObject entry()throws Exception{return new JSONObject().put("api",1).put("min_core",34).put("min_sdk",28).put("version_code",BuildConfig.VERSION_CODE).put("version",BuildConfig.VERSION_NAME);}
 private static void fixture(ModuleManager manager)throws Exception{
  manager.rows.removeAllViews();JSONObject entry=entry();PackageInfo older=new PackageInfo();older.setLongVersionCode(BuildConfig.VERSION_CODE-1);older.versionName="Previous version";
  manager.addCard("dj",entry,null,true);manager.addCard("lab",entry,older,true);manager.addCard("podcasts",entry,null,false);
 }
 private static void verify(ModuleManager manager){
  assertTrue("Manager must be attached to the visible dialog",manager.isAttachedToWindow());
  String[] ids={"dj","lab","podcasts"},labels={"Installed","Update available","Available"};
  for(int i=0;i<ids.length;i++){TextView badge=manager.findViewWithTag("addon-status-"+ids[i]);assertNotNull(badge);assertEquals(labels[i],badge.getText().toString());assertNotNull(badge.getCompoundDrawables()[0]);int fill=((GradientDrawable)badge.getBackground()).getColor().getDefaultColor();assertTrue("Badge text contrast",ColorUtils.calculateContrast(badge.getCurrentTextColor(),fill)>=4.5);assertTrue("Status badges must perform the new details/update action",badge.isClickable());if(badge.getLayout()!=null)assertTrue("Badge text not clipped",badge.getHeight()>=badge.getLayout().getHeight()+badge.getCompoundPaddingTop()+badge.getCompoundPaddingBottom());}
  for(String id:ids){ViewGroup card=manager.findViewWithTag("addon-card-"+id);assertNotNull(card);assertEquals("One action per add-on",1,countButtons(card));assertNotNull(manager.findViewWithTag("addon-action-"+id));}
  for(Button tab:manager.tabs)assertNotEquals("Installed",tab.getText().toString());
 }
 private static int countButtons(ViewGroup group){int count=0;for(int i=0;i<group.getChildCount();i++){View view=group.getChildAt(i);if(view instanceof Button)count++;if(view instanceof ViewGroup)count+=countButtons((ViewGroup)view);}return count;}
 @Test public void allStatusesAreVisibleWithoutAnInstalledTabAndSurviveLargerText()throws Exception{
  android.content.Context context=InstrumentationRegistry.getInstrumentation().getTargetContext();final Configuration[] original=new Configuration[1];final ModuleManager[] manager=new ModuleManager[1];final android.app.AlertDialog[] dialog=new android.app.AlertDialog[1];
  try(ActivityScenario<MainActivity> screen=ActivityScenario.launch(new Intent(context,MainActivity.class).putExtra("module","AMP Library"))){
   try{
    screen.onActivity(a->{original[0]=new Configuration(a.getResources().getConfiguration());ModuleManager view=new ModuleManager(a,false);manager[0]=view;ScrollView scroll=new ScrollView(a);scroll.addView(view);dialog[0]=new android.app.AlertDialog.Builder(a).setTitle("AMP Add-ons").setView(scroll).setPositiveButton("Done",null).show();});
    InstrumentationRegistry.getInstrumentation().waitForIdleSync();screen.onActivity(a->{try{fixture(manager[0]);}catch(Exception error){throw new AssertionError(error);}});InstrumentationRegistry.getInstrumentation().waitForIdleSync();screen.onActivity(a->verify(manager[0]));CardScreenshots.capture("addon-status-badges.png");
    screen.onActivity(a->{try{Configuration large=new Configuration(original[0]);large.fontScale=1.3f;a.getResources().updateConfiguration(large,a.getResources().getDisplayMetrics());fixture(manager[0]);int width=Math.round(340*a.getResources().getDisplayMetrics().density);manager[0].measure(View.MeasureSpec.makeMeasureSpec(width,View.MeasureSpec.EXACTLY),View.MeasureSpec.makeMeasureSpec(0,View.MeasureSpec.UNSPECIFIED));manager[0].layout(0,0,width,manager[0].getMeasuredHeight());verify(manager[0]);}catch(Exception error){throw new AssertionError(error);}});CardScreenshots.capture("addon-status-large-text.png");
   }finally{screen.onActivity(a->{if(dialog[0]!=null)dialog[0].dismiss();if(original[0]!=null)a.getResources().updateConfiguration(original[0],a.getResources().getDisplayMetrics());});}
  }
 }
 @Test public void cachedInstallButtonStaysAvailableWithoutCatalogOrNetwork()throws Exception{
  android.content.Context context=InstrumentationRegistry.getInstrumentation().getTargetContext();android.content.SharedPreferences prefs=context.getSharedPreferences("modules",0);String previous=prefs.getString("cached-podcasts","");java.io.File file=new java.io.File(context.getCacheDir(),"qa-cached-addon-button.apk");try(java.io.FileOutputStream out=new java.io.FileOutputStream(file)){out.write(1);}
  try(ActivityScenario<MainActivity> screen=ActivityScenario.launch(new Intent(context,MainActivity.class).putExtra("module","AMP Library"))){
   prefs.edit().putString("cached-podcasts",new JSONObject().put("path",file.toString()).put("version_code",BuildConfig.VERSION_CODE+1).toString()).commit();
   screen.onActivity(a->{ModuleManager manager=new ModuleManager(a,false);manager.rows.removeAllViews();manager.addCard("podcasts",null,null,false);Button install=manager.findViewWithTag("addon-action-podcasts");assertNotNull("Retained download must not require fetching a catalog",install);assertEquals("Install",install.getText().toString());assertEquals(1,countButtons(manager.findViewWithTag("addon-card-podcasts")));});
  }finally{if(previous.isEmpty())prefs.edit().remove("cached-podcasts").commit();else prefs.edit().putString("cached-podcasts",previous).commit();assertTrue(file.delete());}
 }

}
