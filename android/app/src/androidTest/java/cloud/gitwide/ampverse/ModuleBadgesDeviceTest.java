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
 private static JSONObject entry()throws Exception{return new JSONObject().put("api",1).put("min_core",34).put("min_sdk",28).put("version_code",BuildConfig.VERSION_CODE).put("version",BuildConfig.VERSION_NAME);}
 private static void fixture(ModuleManager manager)throws Exception{
  manager.rows.removeAllViews();JSONObject entry=entry();PackageInfo older=new PackageInfo();older.setLongVersionCode(BuildConfig.VERSION_CODE-1);older.versionName="Previous version";
  manager.addCard("dj",entry,null,true);manager.addCard("lab",entry,older,true);manager.addCard("podcasts",entry,null,false);
 }
 private static void verify(ModuleManager manager){
  assertTrue("Manager must be attached to the visible dialog",manager.isAttachedToWindow());
  String[] ids={"dj","lab","podcasts"},labels={"Installed","Update available","Available"};
  for(int i=0;i<ids.length;i++){TextView badge=manager.findViewWithTag("addon-status-"+ids[i]);assertNotNull(badge);assertEquals(labels[i],badge.getText().toString());assertNotNull(badge.getCompoundDrawables()[0]);int fill=((GradientDrawable)badge.getBackground()).getColor().getDefaultColor();assertTrue("Badge text contrast",ColorUtils.calculateContrast(badge.getCurrentTextColor(),fill)>=4.5);assertFalse("Informational badge is not a misleading button",badge.isClickable());if(badge.getLayout()!=null)assertTrue("Badge text not clipped",badge.getHeight()>=badge.getLayout().getHeight()+badge.getCompoundPaddingTop()+badge.getCompoundPaddingBottom());}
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
