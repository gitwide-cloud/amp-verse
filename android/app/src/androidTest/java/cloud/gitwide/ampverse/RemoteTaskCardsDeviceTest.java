package cloud.gitwide.ampverse;

import android.content.Intent;
import android.content.res.Configuration;
import android.view.*;
import android.widget.*;
import androidx.test.core.app.ActivityScenario;
import androidx.test.platform.app.InstrumentationRegistry;
import org.json.JSONArray;
import org.json.JSONObject;
import org.junit.Test;
import java.lang.reflect.*;
import java.net.InetAddress;
import java.nio.charset.StandardCharsets;
import static org.junit.Assert.*;

/** Populated screenshot inventory is test-only; no hosts or credentials are persisted. */
public class RemoteTaskCardsDeviceTest {
 @Test public void phoneRemotePasswordKeepsPermissionSeparateAndConfirmsOpenControlOnce()throws Exception{
  org.junit.Assume.assumeTrue(BuildConfig.EDITION.equals("full"));android.content.Context context=InstrumentationRegistry.getInstrumentation().getTargetContext();
  PhoneRemotePolicy policy=new PhoneRemotePolicy();policy.configure(true,"fixture-only");java.util.concurrent.atomic.AtomicInteger changes=new java.util.concurrent.atomic.AtomicInteger();CastPanel[] panel=new CastPanel[1];
  androidx.test.uiautomator.UiDevice device=androidx.test.uiautomator.UiDevice.getInstance(InstrumentationRegistry.getInstrumentation());
  try(ActivityScenario<MainActivity> screen=ActivityScenario.launch(new Intent(context,MainActivity.class).putExtra("module","AMP Library"))){
   try{
   screen.onActivity(activity->{try{panel[0]=new CastPanel(activity,new Appearance(activity),new CastPanel.Listener(){public boolean phoneRemoteAllowed(){return policy.allowed();}public boolean phoneRemoteHasPassword(){return !policy.password().isEmpty();}public String phoneRemoteControl(boolean enabled,String value){policy.configure(enabled,value);changes.incrementAndGet();return "Fixture settings saved";}public void listen(String url,String name){fail("Settings must not start audio");}public void stopListening(){fail("Settings must not stop audio");}});Method open=CastPanel.class.getDeclaredMethod("phoneRemoteSettings");open.setAccessible(true);open.invoke(panel[0]);}catch(Exception error){throw new AssertionError(error);}});
   assertNotNull(device.wait(androidx.test.uiautomator.Until.findObject(androidx.test.uiautomator.By.text("Remote control password")),3000));assertTrue(device.hasObject(androidx.test.uiautomator.By.text("Other devices on your Wi-Fi can control this phone's music while it's playing. Set a password so only people you choose can.")));
   device.findObject(androidx.test.uiautomator.By.text("Show password")).click();CardScreenshots.capture("phone-remote-password.png");device.findObject(androidx.test.uiautomator.By.text("Save")).click();InstrumentationRegistry.getInstrumentation().waitForIdleSync();assertEquals("fixture-only",policy.password());assertTrue(policy.allowed());assertEquals(1,changes.get());
   screen.onActivity(activity->{try{Method open=CastPanel.class.getDeclaredMethod("phoneRemoteSettings");open.setAccessible(true);open.invoke(panel[0]);}catch(Exception error){throw new AssertionError(error);}});
   device.wait(androidx.test.uiautomator.Until.findObject(androidx.test.uiautomator.By.text("Delete password")),3000).click();InstrumentationRegistry.getInstrumentation().waitForIdleSync();assertNotNull(device.wait(androidx.test.uiautomator.Until.findObject(androidx.test.uiautomator.By.text("Delete remote control password?")),3000));assertEquals(1,changes.get());CardScreenshots.capture("phone-remote-open-control-confirmation.png");device.findObject(androidx.test.uiautomator.By.text("Cancel")).click();InstrumentationRegistry.getInstrumentation().waitForIdleSync();assertEquals("fixture-only",policy.password());
   assertTrue(device.wait(androidx.test.uiautomator.Until.gone(androidx.test.uiautomator.By.text("Delete remote control password?")),3000));device.wait(androidx.test.uiautomator.Until.findObject(androidx.test.uiautomator.By.text("Delete password")),3000).click();assertNotNull(device.wait(androidx.test.uiautomator.Until.findObject(androidx.test.uiautomator.By.text("Delete remote control password?")),3000));device.wait(androidx.test.uiautomator.Until.findObject(androidx.test.uiautomator.By.res("android:id/button1").text("Delete password")),3000).click();InstrumentationRegistry.getInstrumentation().waitForIdleSync();assertEquals("",policy.password());assertEquals(2,changes.get());assertTrue(policy.allowed());
   screen.onActivity(activity->{try{Switch permission=(Switch)field(panel[0],CastPanel.class,"allowPhoneRemote");permission.performClick();assertFalse(policy.allowed());assertEquals(3,changes.get());permission.performClick();}catch(Exception error){throw new AssertionError(error);}});
   assertNotNull(device.wait(androidx.test.uiautomator.Until.findObject(androidx.test.uiautomator.By.text("Allow control without a password?")),3000));device.findObject(androidx.test.uiautomator.By.text("Cancel")).click();InstrumentationRegistry.getInstrumentation().waitForIdleSync();assertFalse(policy.allowed());assertEquals(3,changes.get());
   screen.onActivity(activity->{try{((Switch)field(panel[0],CastPanel.class,"allowPhoneRemote")).performClick();}catch(Exception error){throw new AssertionError(error);}});device.wait(androidx.test.uiautomator.Until.findObject(androidx.test.uiautomator.By.text("Allow")),3000).click();InstrumentationRegistry.getInstrumentation().waitForIdleSync();assertTrue(policy.allowed());assertEquals(4,changes.get());
   }finally{screen.onActivity(activity->{if(panel[0]!=null)panel[0].close();});}
  }
 }
 @Test public void contentDialogKeepsCapturedDeckAndShowsRejectionWithoutDisconnecting()throws Exception{
  org.junit.Assume.assumeTrue(BuildConfig.EDITION.equals("full"));
  android.content.Context context=InstrumentationRegistry.getInstrumentation().getTargetContext();
  RemotePanel[] panel=new RemotePanel[1];
  java.util.concurrent.ExecutorService serverWorker=java.util.concurrent.Executors.newSingleThreadExecutor();
  try(java.net.ServerSocket server=new java.net.ServerSocket(0,1,InetAddress.getByName("127.0.0.1"));
      ActivityScenario<MainActivity> screen=ActivityScenario.launch(new Intent(context,MainActivity.class).putExtra("module","AMP Remote").addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))){
   java.util.concurrent.Future<JSONObject> received=serverWorker.submit(()->{
    try(java.net.Socket socket=server.accept()){
     socket.setSoTimeout(5000);
     java.io.BufferedReader reader=new java.io.BufferedReader(new java.io.InputStreamReader(socket.getInputStream(),StandardCharsets.UTF_8));
     assertEquals("POST /api/v1/command HTTP/1.1",reader.readLine());String line;int length=0;boolean session=false;
     while((line=reader.readLine())!=null&&!line.isEmpty()){
      String header=line.toLowerCase(java.util.Locale.ROOT);
      if(header.startsWith("content-length:"))length=Integer.parseInt(line.substring(15).trim());
      if(header.equals("x-amp-session: captured-session"))session=true;
     }
     assertTrue(session);assertTrue(length>0&&length<8192);char[] body=new char[length];int count=0;
     while(count<length){int n=reader.read(body,count,length-count);if(n<0)throw new java.io.EOFException();count+=n;}
     byte[] reply="{\"error\":\"Song changed; refresh before marking.\"}".getBytes(StandardCharsets.UTF_8);
     socket.getOutputStream().write(("HTTP/1.1 409 Conflict\r\nContent-Type: application/json\r\nContent-Length: "+reply.length+"\r\nConnection: close\r\n\r\n").getBytes(StandardCharsets.US_ASCII));
     socket.getOutputStream().write(reply);return new JSONObject(new String(body));
    }
   });
   screen.onActivity(activity->{try{
    panel[0]=populate(activity);
    for(String name:new String[]{"base","session","deck"}){Field f=RemotePanel.class.getDeclaredField(name);f.setAccessible(true);f.set(panel[0],name.equals("base")?"http://127.0.0.1:"+server.getLocalPort():name.equals("session")?"captured-session":"a3");}
    Field connected=RemotePanel.class.getDeclaredField("connected");connected.setAccessible(true);connected.setBoolean(panel[0],true);
    JSONObject state=new JSONObject().put("deck_layers",new org.json.JSONArray().put(new JSONObject().put("deck","a3").put("loaded",true).put("title","Original track").put("advisory_token",String.join("",java.util.Collections.nCopies(64,"a")))));
    Field latest=RemotePanel.class.getDeclaredField("latestState");latest.setAccessible(true);latest.set(panel[0],state);
    ((View)field(panel[0],RemotePanel.class,"controls")).setVisibility(View.VISIBLE);
    View marking=text(panel[0],"Mark selected song · Clean / Explicit");assertNotNull(marking);assertTrue(marking.performClick());
   }catch(Exception error){throw new AssertionError(error);}});
   androidx.test.uiautomator.UiDevice device=androidx.test.uiautomator.UiDevice.getInstance(InstrumentationRegistry.getInstrumentation());
   assertTrue(device.wait(androidx.test.uiautomator.Until.hasObject(androidx.test.uiautomator.By.text("Mark Original track")),3000));
   androidx.test.uiautomator.UiObject2 cancel=device.wait(androidx.test.uiautomator.Until.findObject(androidx.test.uiautomator.By.res("android:id/button2")),3000);assertNotNull("Native negative/Cancel button",cancel);cancel.click();
   InstrumentationRegistry.getInstrumentation().waitForIdleSync();
   ((java.util.concurrent.ExecutorService)field(panel[0],RemotePanel.class,"worker")).submit(()->{}).get(5,java.util.concurrent.TimeUnit.SECONDS);
   assertFalse("Cancelling a review must not send a command",received.isDone());
   screen.onActivity(activity->{View marking=text(panel[0],"Mark selected song · Clean / Explicit");assertNotNull(marking);assertTrue(marking.performClick());});
   assertTrue(device.wait(androidx.test.uiautomator.Until.hasObject(androidx.test.uiautomator.By.text("Mark Original track")),3000));
   screen.onActivity(activity->{try{
    Field deck=RemotePanel.class.getDeclaredField("deck");deck.setAccessible(true);deck.set(panel[0],"b2");
    JSONObject state=(JSONObject)field(panel[0],RemotePanel.class,"latestState");state.getJSONArray("deck_layers").getJSONObject(0).put("title","Replacement track").put("advisory_token",String.join("",java.util.Collections.nCopies(64,"b")));
   }catch(Exception error){throw new AssertionError(error);}});
   androidx.test.uiautomator.UiObject2 explicit=device.wait(androidx.test.uiautomator.Until.findObject(androidx.test.uiautomator.By.text("Explicit")),3000);assertNotNull(explicit);explicit.click();
   JSONObject command=received.get(5,java.util.concurrent.TimeUnit.SECONDS);assertEquals("mark_content",command.getString("action"));assertEquals("a3",command.getString("deck"));assertEquals("Explicit",command.getString("value"));assertEquals(String.join("",java.util.Collections.nCopies(64,"a")),command.getString("expected"));
   ((java.util.concurrent.ExecutorService)field(panel[0],RemotePanel.class,"worker")).submit(()->{}).get(5,java.util.concurrent.TimeUnit.SECONDS);
   InstrumentationRegistry.getInstrumentation().waitForIdleSync();
   screen.onActivity(activity->{try{assertTrue((boolean)field(panel[0],RemotePanel.class,"connected"));String message=((TextView)field(panel[0],RemotePanel.class,"status")).getText().toString();assertTrue(message,message.contains("Content marking not confirmed")&&message.contains("Song changed"));}catch(Exception error){throw new AssertionError(error);}});
  }finally{serverWorker.shutdownNow();if(panel[0]!=null)InstrumentationRegistry.getInstrumentation().runOnMainSync(()->panel[0].close());}
 }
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
 @Test public void webShortcutOnlyListsServersAndKeepsPlaybackAlone()throws Exception{
  org.junit.Assume.assumeTrue(BuildConfig.EDITION.equals("full"));
  android.content.Context context=InstrumentationRegistry.getInstrumentation().getTargetContext();
  try(ActivityScenario<MainActivity> screen=ActivityScenario.launch(new Intent(context,MainActivity.class).putExtra("module","AMP Remote").addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))){
   screen.onActivity(activity->{try{
    RemotePanel panel=populate(activity);
    String owner=PlaybackService.owner();
    View shortcut=text(panel,"Web UI");
    assertNotNull(shortcut);
    assertSame(panel,shortcut.getParent());
    shortcut.performClick();
    assertNotNull(text(panel,"No server web pages found. Tap Refresh or add a server manually."));
    JSONObject server=new JSONObject().put("kind","library").put("id","one").put("base","http://192.168.10.11:8787")
            .put("capabilities",new JSONObject().put("full_web_ui",1));
    JSONObject other=new JSONObject(server.toString()).put("id","two").put("base","http://192.168.10.12:9187");
    JSONArray rows=new JSONArray().put(server).put(other)
            .put(new JSONObject(server.toString()).put("kind","control"))
            .put(new JSONObject(server.toString()).put("capabilities",new JSONObject()));
    Method changed=RemotePanel.class.getDeclaredMethod("registryChanged",JSONObject.class,String.class);
    changed.setAccessible(true);
    changed.invoke(panel,new JSONObject().put("servers",rows),"");
    assertEquals(java.util.Arrays.asList(server,other),field(panel,RemotePanel.class,"webServers"));
    changed.invoke(panel,new JSONObject(),"");
    assertTrue(((java.util.List<?>)field(panel,RemotePanel.class,"webServers")).isEmpty());
    assertEquals(owner,PlaybackService.owner());
   }catch(Exception error){throw new AssertionError(error);}});
  }
 }
 @Test public void namedCardsMatchTasksAndRemainUsableWithLargerText()throws Exception{
  org.junit.Assume.assumeTrue(BuildConfig.EDITION.equals("full"));
  android.content.Context context=InstrumentationRegistry.getInstrumentation().getTargetContext();
  Intent intent=new Intent(context,MainActivity.class).putExtra("module","AMP Remote").addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
  try(QualificationDisplay display=QualificationDisplay.prepare(context,intent);
      ActivityScenario<MainActivity> screen=ActivityScenario.launch(intent,display.options())){
    screen.onActivity(display::verify);
   final Configuration[] original=new Configuration[1];
   try{
    screen.onActivity(activity->{try{original[0]=new Configuration(activity.getResources().getConfiguration());RemotePanel panel=populate(activity);assertNotNull(text(panel,"Available to control"));assertNotNull(text(panel,"OFFICECOMP"));assertNotNull(text(panel,"AMP Radio · Update required for remote control"));assertEquals(View.GONE,((View)field(panel,RemotePanel.class,"connectionOptions")).getVisibility());assertEquals(View.GONE,((View)field(panel,RemotePanel.class,"controls")).getVisibility());}catch(Exception e){throw new AssertionError(e);}});
    InstrumentationRegistry.getInstrumentation().waitForIdleSync();
    screen.onActivity(activity->{try{RemotePanel panel=(RemotePanel)field(activity,MainActivity.class,"remotePanel");String owner=PlaybackService.owner();text(panel,"Control").performClick();assertEquals(View.VISIBLE,((View)field(panel,RemotePanel.class,"connectionOptions")).getVisibility());assertEquals(owner,PlaybackService.owner());((EditText)field(panel,RemotePanel.class,"address")).setText("http://127.0.0.1:8790");Method connect=RemotePanel.class.getDeclaredMethod("connect");connect.setAccessible(true);connect.invoke(panel);TextView connection=panel.findViewWithTag("remote-connection-status");
      assertNotNull(connection);
      assertEquals("Not connected",connection.getText().toString());
      assertSame(panel,connection.getParent());
      assertNull(text(panel,"Connected host"));
      assertEquals(View.GONE,((View)field(panel,RemotePanel.class,"connectedCard")).getVisibility());assertEquals(View.GONE,((View)field(panel,RemotePanel.class,"controls")).getVisibility());assertEquals(owner,PlaybackService.owner());}catch(Exception e){throw new AssertionError(e);}});
    screen.onActivity(activity->{try{Configuration large=new Configuration(original[0]);large.fontScale=1.3f;activity.getResources().updateConfiguration(large,activity.getResources().getDisplayMetrics());RemotePanel panel=populate(activity);
      // Layout fixture only: reveal actual connected cards before measuring them.
      for(String name:new String[]{"connectedCard","controls","libraryCard","search","songs"})((View)field(panel,RemotePanel.class,name)).setVisibility(View.VISIBLE);
      ((TextView)field(panel,RemotePanel.class,"connectedHost")).setText("OFFICECOMP");((TextView)field(panel,RemotePanel.class,"outputRoute")).setText("Audio plays on OFFICECOMP");
      assertEquals(View.VISIBLE,((View)field(panel,RemotePanel.class,"controls")).getVisibility());assertEquals(View.VISIBLE,((View)field(panel,RemotePanel.class,"libraryCard")).getVisibility());assertEquals(View.VISIBLE,((View)field(panel,RemotePanel.class,"transport")).getVisibility());
      int width=Math.round(380*activity.getResources().getDisplayMetrics().density);panel.measure(View.MeasureSpec.makeMeasureSpec(width,View.MeasureSpec.EXACTLY),View.MeasureSpec.makeMeasureSpec(0,View.MeasureSpec.UNSPECIFIED));panel.layout(0,0,width,panel.getMeasuredHeight());targets(panel,activity.getResources().getDisplayMetrics().density);assertNotNull(text(panel,"Control"));assertTrue(text(panel,"Play").isShown());assertTrue(text(panel,"Pause").isShown());assertTrue(text(panel,"Stop").isShown());assertTrue(text(panel,"Previous").isShown());assertTrue(text(panel,"Next").isShown());
      JSONObject state=new JSONObject().put("amp",new JSONObject().put("current_song","Fixture track").put("playback_state","paused").put("shuffle",false).put("repeat",true));call(panel,"showState",JSONObject.class,state);assertNotNull(text(panel,"Shuffle · Off"));assertNotNull(text(panel,"Repeat · On"));JSONObject report=new JSONObject().put("ready",true).put("last_id","mix-1").put("outgoing","First song").put("incoming","Second song").put("flagged",false);state.getJSONObject("amp").put("mix_report",report);call(panel,"showState",JSONObject.class,state);assertTrue(((View)field(panel,RemotePanel.class,"flagMix")).isEnabled());assertNotNull(text(panel,"Last mix: First song → Second song"));report.put("flagged",true);call(panel,"showState",JSONObject.class,state);assertNotNull(text(panel,"Last mix: First song → Second song · Flagged"));report.put("error","History unavailable");call(panel,"showState",JSONObject.class,state);assertFalse(((View)field(panel,RemotePanel.class,"flagMix")).isEnabled());
      call(panel,"showState",JSONObject.class,new JSONObject());assertFalse(((View)field(panel,RemotePanel.class,"shuffle")).isEnabled());assertFalse(((View)field(panel,RemotePanel.class,"flagMix")).isEnabled());
    }catch(Exception e){throw new AssertionError(e);}});
    InstrumentationRegistry.getInstrumentation().waitForIdleSync();
    screen.onActivity(activity->{try{RemotePanel panel=(RemotePanel)field(activity,MainActivity.class,"remotePanel");View transport=(View)field(panel,RemotePanel.class,"transport");transport.requestRectangleOnScreen(new android.graphics.Rect(0,0,transport.getWidth(),transport.getHeight()),false);}catch(Exception e){throw new AssertionError(e);}});
    InstrumentationRegistry.getInstrumentation().waitForIdleSync();
   }finally{screen.onActivity(activity->{if(original[0]!=null)activity.getResources().updateConfiguration(original[0],activity.getResources().getDisplayMetrics());});}
  }
 }
 @Test public void isolatedWebShortcut()throws Exception{
  android.app.Instrumentation runner=InstrumentationRegistry.getInstrumentation();
  android.content.Context context=runner.getTargetContext();
  assertEquals("cloud.gitwide.ampverse.qualification",context.getPackageName());
  String base=InstrumentationRegistry.getArguments().getString("ampQualifyBase");
  String expected=InstrumentationRegistry.getArguments().getString("ampQualifyServer");
  LibraryDiscovery.Host host=LibraryDiscovery.probe(base);
  assertEquals(expected,host.server);
  ServerConnections connections=ServerConnections.get(context);
  connections.remember(host);
  java.util.concurrent.ArrayBlockingQueue<Intent> opened=new java.util.concurrent.ArrayBlockingQueue<>(1);
  android.app.Instrumentation.ActivityMonitor monitor=new android.app.Instrumentation.ActivityMonitor(){
    @Override public android.app.Instrumentation.ActivityResult onStartActivity(Intent intent){
      if(!Intent.ACTION_VIEW.equals(intent.getAction()))return null;
      opened.offer(intent);
      return new android.app.Instrumentation.ActivityResult(0,null);
    }
  };
  runner.addMonitor(monitor);
  try(ActivityScenario<MainActivity> screen=ActivityScenario.launch(new Intent(context,MainActivity.class).putExtra("module","AMP Remote").addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))){
    JSONObject snapshot=connections.registry.snapshot();
    String selected=snapshot.optString("selected");
    JSONObject saved=connections.registry.server(expected);
    assertTrue(RemotePanel.hasWebUi(saved));
    screen.onActivity(activity->{try{
       RemotePanel panel=populate(activity);
       Method changed=RemotePanel.class.getDeclaredMethod("registryChanged",JSONObject.class,String.class);
       changed.setAccessible(true);
       changed.invoke(panel,new JSONObject().put("servers",new JSONArray().put(saved)),"");
       text(panel,"Web UI").performClick();
    }catch(Exception error){throw new AssertionError(error);}});
    Intent view=opened.poll(8,java.util.concurrent.TimeUnit.SECONDS);
    assertNotNull("No verified browser handoff",view);
    assertEquals(base,view.getDataString());
    assertEquals(selected,connections.registry.snapshot().optString("selected"));
  }finally{runner.removeMonitor(monitor);connections.registry.remove(expected);}
 }
}
