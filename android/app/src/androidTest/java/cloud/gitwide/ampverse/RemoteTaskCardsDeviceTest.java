package cloud.gitwide.ampverse;

import android.content.Intent;
import android.content.res.Configuration;
import android.view.*;
import android.widget.*;
import androidx.test.core.app.ActivityScenario;
import androidx.test.platform.app.InstrumentationRegistry;
import org.json.JSONObject;
import org.junit.Test;
import java.lang.reflect.*;
import java.net.InetAddress;
import java.nio.charset.StandardCharsets;
import static org.junit.Assert.*;

/** Populated screenshot inventory is test-only; no hosts or credentials are persisted. */
public class RemoteTaskCardsDeviceTest {
 private static Object field(Object value,Class<?> owner,String name)throws Exception{Field f=owner.getDeclaredField(name);f.setAccessible(true);return f.get(value);}
 private static void call(RemotePanel panel,String name,Class<?> type,Object value)throws Exception{Method m=RemotePanel.class.getDeclaredMethod(name,type);m.setAccessible(true);m.invoke(panel,value);}
 private static View text(View root,String value){if(root instanceof TextView&&value.contentEquals(((TextView)root).getText()))return root;if(root instanceof ViewGroup)for(int i=0;i<((ViewGroup)root).getChildCount();i++){View found=text(((ViewGroup)root).getChildAt(i),value);if(found!=null)return found;}return null;}
 private static ControlDiscovery.Server computer(String name)throws Exception{byte[] bytes=new JSONObject().put("protocol",1).put("service","amp-control").put("session",name+"-fixture").put("name",name).put("port",8790).put("password_required",true).toString().getBytes(StandardCharsets.UTF_8);return ControlDiscovery.parse(bytes,bytes.length,InetAddress.getByName("192.168.10.10"));}
 private static RemotePanel populate(MainActivity activity)throws Exception{
  RemotePanel old=(RemotePanel)field(activity,MainActivity.class,"remotePanel");ViewGroup parent=(ViewGroup)old.getParent();int index=parent.indexOfChild(old);old.close();parent.removeView(old);
  RemotePanel panel=new RemotePanel(activity,new Appearance(activity),false);parent.addView(panel,index);Field own=MainActivity.class.getDeclaredField("remotePanel");own.setAccessible(true);own.set(activity,panel);
  call(panel,"addControlHost",ControlDiscovery.Server.class,computer("OFFICECOMP"));call(panel,"addControlHost",ControlDiscovery.Server.class,computer("Sager"));
  byte[] station=new JSONObject().put("protocol",1).put("service","amp-cast").put("server_id","fixture-server").put("station_id","fixture-station").put("name","AMP Radio").put("host_label","Sager").put("port",8787).toString().getBytes(StandardCharsets.UTF_8);
  call(panel,"addStationHost",CastDiscovery.Server.class,CastDiscovery.parse(station,station.length,InetAddress.getByName("192.168.10.11")));
  return panel;
 }
 private static void targets(View root,float density){if(root.getVisibility()!=View.VISIBLE)return;if(root instanceof Button){assertTrue("Touch target too short",root.getMeasuredHeight()>=48*density-1);TextView button=(TextView)root;if(button.getLayout()!=null)assertTrue("Clipped button text",button.getMeasuredHeight()>=button.getLayout().getHeight()+button.getCompoundPaddingTop()+button.getCompoundPaddingBottom());}if(root instanceof ViewGroup)for(int i=0;i<((ViewGroup)root).getChildCount();i++)targets(((ViewGroup)root).getChildAt(i),density);}
 @Test public void namedCardsMatchTasksAndRemainUsableWithLargerText()throws Exception{
  org.junit.Assume.assumeTrue(BuildConfig.EDITION.equals("full"));
  android.content.Context context=InstrumentationRegistry.getInstrumentation().getTargetContext();
  try(ActivityScenario<MainActivity> screen=ActivityScenario.launch(new Intent(context,MainActivity.class).putExtra("module","AMP Remote").addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))){
   final Configuration[] original=new Configuration[1];
   try{
    screen.onActivity(activity->{try{original[0]=new Configuration(activity.getResources().getConfiguration());RemotePanel panel=populate(activity);assertNotNull(text(panel,"Available to control"));assertNotNull(text(panel,"OFFICECOMP"));assertNotNull(text(panel,"AMP Radio · Update required for remote control"));assertEquals(View.GONE,((View)field(panel,RemotePanel.class,"connectionOptions")).getVisibility());assertEquals(View.GONE,((View)field(panel,RemotePanel.class,"controls")).getVisibility());}catch(Exception e){throw new AssertionError(e);}});
    InstrumentationRegistry.getInstrumentation().waitForIdleSync();CardScreenshots.capture("remote-named-private-fixtures.png");
    screen.onActivity(activity->{try{RemotePanel panel=(RemotePanel)field(activity,MainActivity.class,"remotePanel");String owner=PlaybackService.owner();text(panel,"Control").performClick();assertEquals(View.VISIBLE,((View)field(panel,RemotePanel.class,"connectionOptions")).getVisibility());assertEquals(owner,PlaybackService.owner());((EditText)field(panel,RemotePanel.class,"address")).setText("http://127.0.0.1:8790");Method connect=RemotePanel.class.getDeclaredMethod("connect");connect.setAccessible(true);connect.invoke(panel);assertEquals("Not connected",((TextView)field(panel,RemotePanel.class,"connectedHost")).getText().toString());assertEquals(View.GONE,((View)field(panel,RemotePanel.class,"controls")).getVisibility());assertEquals(owner,PlaybackService.owner());}catch(Exception e){throw new AssertionError(e);}});
    screen.onActivity(activity->{try{Configuration large=new Configuration(original[0]);large.fontScale=1.3f;activity.getResources().updateConfiguration(large,activity.getResources().getDisplayMetrics());RemotePanel panel=populate(activity);
      // Layout fixture only: reveal actual connected cards before measuring them.
      for(String name:new String[]{"connectedCard","controls","libraryCard","search","songs"})((View)field(panel,RemotePanel.class,name)).setVisibility(View.VISIBLE);
      ((TextView)field(panel,RemotePanel.class,"connectedHost")).setText("OFFICECOMP");((TextView)field(panel,RemotePanel.class,"outputRoute")).setText("Audio plays on OFFICECOMP");
      assertEquals(View.VISIBLE,((View)field(panel,RemotePanel.class,"controls")).getVisibility());assertEquals(View.VISIBLE,((View)field(panel,RemotePanel.class,"libraryCard")).getVisibility());assertEquals(View.VISIBLE,((View)field(panel,RemotePanel.class,"transport")).getVisibility());
      int width=Math.round(380*activity.getResources().getDisplayMetrics().density);panel.measure(View.MeasureSpec.makeMeasureSpec(width,View.MeasureSpec.EXACTLY),View.MeasureSpec.makeMeasureSpec(0,View.MeasureSpec.UNSPECIFIED));panel.layout(0,0,width,panel.getMeasuredHeight());targets(panel,activity.getResources().getDisplayMetrics().density);assertNotNull(text(panel,"Control"));assertTrue(text(panel,"Play").isShown());assertTrue(text(panel,"Pause").isShown());assertTrue(text(panel,"Stop").isShown());assertTrue(text(panel,"Previous").isShown());assertTrue(text(panel,"Next").isShown());
      JSONObject state=new JSONObject().put("amp",new JSONObject().put("current_song","Fixture track").put("playback_state","paused").put("shuffle",false).put("repeat",true));call(panel,"showState",JSONObject.class,state);assertNotNull(text(panel,"Shuffle · Off"));assertNotNull(text(panel,"Repeat · On"));JSONObject report=new JSONObject().put("ready",true).put("last_id","mix-1").put("outgoing","First song").put("incoming","Second song").put("flagged",false);state.getJSONObject("amp").put("mix_report",report);call(panel,"showState",JSONObject.class,state);assertTrue(((View)field(panel,RemotePanel.class,"flagMix")).isEnabled());assertNotNull(text(panel,"Last mix: First song → Second song"));report.put("flagged",true);call(panel,"showState",JSONObject.class,state);assertNotNull(text(panel,"Last mix: First song → Second song · Flagged"));report.put("error","History unavailable");call(panel,"showState",JSONObject.class,state);assertFalse(((View)field(panel,RemotePanel.class,"flagMix")).isEnabled());
      call(panel,"showState",JSONObject.class,new JSONObject());assertFalse(((View)field(panel,RemotePanel.class,"shuffle")).isEnabled());assertFalse(((View)field(panel,RemotePanel.class,"flagMix")).isEnabled());
    }catch(Exception e){throw new AssertionError(e);}});
    InstrumentationRegistry.getInstrumentation().waitForIdleSync();CardScreenshots.capture("remote-named-large-text-private-fixtures.png");
    screen.onActivity(activity->{try{RemotePanel panel=(RemotePanel)field(activity,MainActivity.class,"remotePanel");View transport=(View)field(panel,RemotePanel.class,"transport");transport.requestRectangleOnScreen(new android.graphics.Rect(0,0,transport.getWidth(),transport.getHeight()),false);}catch(Exception e){throw new AssertionError(e);}});
    InstrumentationRegistry.getInstrumentation().waitForIdleSync();CardScreenshots.capture("remote-connected-large-text-private-fixtures.png");
   }finally{screen.onActivity(activity->{if(original[0]!=null)activity.getResources().updateConfiguration(original[0],activity.getResources().getDisplayMetrics());});}
  }
 }
}
