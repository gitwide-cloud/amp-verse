package cloud.gitwide.ampverse;

import android.content.*;
import android.view.*;
import android.widget.*;
import androidx.media3.common.MediaItem;
import androidx.test.core.app.ActivityScenario;
import androidx.test.ext.junit.runners.AndroidJUnit4;
import androidx.test.platform.app.InstrumentationRegistry;
import java.util.*;
import org.junit.*;
import org.junit.runner.RunWith;
import static org.junit.Assert.*;

@RunWith(AndroidJUnit4.class)
@androidx.annotation.OptIn(markerClass=androidx.media3.common.util.UnstableApi.class)
public class DjLoadPadsDeviceTest {
    @Test public void verticalMixerFaderAcceptsTouchAndKeyboardWithoutChangingMasterOrCrossfade()throws Exception{
        Context context=InstrumentationRegistry.getInstrumentation().getTargetContext();
        try(ActivityScenario<MainActivity> scenario=ActivityScenario.launch(new Intent(context,MainActivity.class))){
            java.util.concurrent.atomic.AtomicBoolean ready=new java.util.concurrent.atomic.AtomicBoolean();long until=android.os.SystemClock.elapsedRealtime()+6000;
            while(!ready.get()&&android.os.SystemClock.elapsedRealtime()<until){scenario.onActivity(a->ready.set(PlaybackService.dj()!=null));if(!ready.get())Thread.sleep(40);}assertTrue("DJ service connects",ready.get());
            scenario.onActivity(a->{try{
                DjEngine e=PlaybackService.dj();float master=e.master,crossfade=e.fader,cue=e.decks[2].getVolume();
                try{
                    DjPanel panel=new DjPanel(a,new Appearance(a),e,new DjPanel.Host(){public void effect(int s,int p){}public void beforeMainPlay(){}public void equalizer(){}});
                    LinearLayout form=new LinearLayout(a);form.setOrientation(LinearLayout.VERTICAL);form.setLayoutDirection(View.LAYOUT_DIRECTION_RTL);a.setContentView(form);
                    java.lang.reflect.Method factory=DjPanel.class.getDeclaredMethod("mixerFader",LinearLayout.class,String.class,int.class,int.class,int.class,int.class,int.class,java.util.function.IntConsumer.class);factory.setAccessible(true);
                    SeekBar bar=(SeekBar)factory.invoke(panel,form,"Fixture cue",100,70,70,0,DjEngine.AMBER,(java.util.function.IntConsumer)p->e.cueVolume(0,p/100f));
                    int width=(int)(360*a.getResources().getDisplayMetrics().density),height=(int)(800*a.getResources().getDisplayMetrics().density);form.measure(View.MeasureSpec.makeMeasureSpec(width,View.MeasureSpec.EXACTLY),View.MeasureSpec.makeMeasureSpec(height,View.MeasureSpec.EXACTLY));form.layout(0,0,width,height);
                    View rail=(View)bar.getParent();assertEquals(-90f,bar.getRotation(),0);assertEquals("Vertical faders always increase upward, including RTL",View.LAYOUT_DIRECTION_LTR,bar.getLayoutDirection());assertTrue(rail.getWidth()>=48*a.getResources().getDisplayMetrics().density);assertTrue(rail.getHeight()>rail.getWidth());
                    touchRail(rail,.05f);assertTrue("Top of the rail raises the real cue level",e.decks[2].getVolume()>.9f);
                    touchRail(rail,.95f);assertTrue("Bottom of the rail lowers the real cue level",e.decks[2].getVolume()<.1f);
                    bar.setProgress(50);bar.requestFocus();bar.onKeyDown(android.view.KeyEvent.KEYCODE_DPAD_UP,new android.view.KeyEvent(android.view.KeyEvent.ACTION_DOWN,android.view.KeyEvent.KEYCODE_DPAD_UP));assertTrue("Up raises the fader",bar.getProgress()>50);assertEquals(bar.getProgress()/100f,e.decks[2].getVolume(),.001f);
                    Button reset=findButton(form,"Reset");assertNotNull(reset);reset.performClick();assertEquals(70,bar.getProgress());assertEquals(.7f,e.decks[2].getVolume(),.001f);assertEquals(master,e.master,0);assertEquals(crossfade,e.fader,0);
                    final int[] signed={0};SeekBar pitch=(SeekBar)factory.invoke(panel,form,"Fixture pitch",32,16,16,-16,DjEngine.AMBER,(java.util.function.IntConsumer)p->signed[0]=p-16);
                    android.view.accessibility.AccessibilityNodeInfo node=pitch.createAccessibilityNodeInfo();assertEquals(-16f,node.getRangeInfo().getMin(),0);assertEquals(16f,node.getRangeInfo().getMax(),0);assertEquals(0f,node.getRangeInfo().getCurrent(),0);
                    android.os.Bundle argument=new android.os.Bundle();argument.putFloat(android.view.accessibility.AccessibilityNodeInfo.ACTION_ARGUMENT_PROGRESS_VALUE,-8);assertTrue(pitch.performAccessibilityAction(android.view.accessibility.AccessibilityNodeInfo.AccessibilityAction.ACTION_SET_PROGRESS.getId(),argument));assertEquals(8,pitch.getProgress());assertEquals(-8,signed[0]);assertEquals(-8f,argument.getFloat(android.view.accessibility.AccessibilityNodeInfo.ACTION_ARGUMENT_PROGRESS_VALUE),0);
                }finally{e.cueVolume(0,cue);}
            }catch(Exception error){throw new AssertionError(error);}});
        }
    }
    private static void touchRail(View rail,float fraction){long now=android.os.SystemClock.uptimeMillis();for(int action:new int[]{android.view.MotionEvent.ACTION_DOWN,android.view.MotionEvent.ACTION_UP}){android.view.MotionEvent event=android.view.MotionEvent.obtain(now,now+1,action,rail.getWidth()/2f,rail.getHeight()*fraction,0);try{assertTrue("Fader consumes touch",rail.dispatchTouchEvent(event));}finally{event.recycle();}}}
    private static Button findButton(View view,String text){if(view instanceof Button&&text.contentEquals(((Button)view).getText()))return (Button)view;if(view instanceof ViewGroup)for(int i=0;i<((ViewGroup)view).getChildCount();i++){Button match=findButton(((ViewGroup)view).getChildAt(i),text);if(match!=null)return match;}return null;}
    @Test public void confirmedStreamMarkingKeepsThePlayingPeriodCuesAndFrozenGain()throws Exception{verifyStreamMarkingContinuity(true);}
    @Test public void confirmedStreamMarkingKeepsLegacyPlaybackWithoutInventingGain()throws Exception{verifyStreamMarkingContinuity(false);}
    private static void verifyStreamMarkingContinuity(boolean owned)throws Exception{
        byte[] audio;try(java.io.InputStream input=InstrumentationRegistry.getInstrumentation().getContext().getAssets().open("loudness-probe-tone.mp3")){audio=input.readAllBytes();}assertTrue(audio.length>0&&audio.length<65536);
        StringBuilder hash=new StringBuilder();for(byte b:java.security.MessageDigest.getInstance("SHA-256").digest(audio))hash.append(String.format(Locale.ROOT,"%02x",b&255));
        Context context=InstrumentationRegistry.getInstrumentation().getTargetContext();
        SharedPreferences preferences=context.getSharedPreferences("settings",0);boolean hadMode=preferences.contains("owned-pcm-master-candidate"),previousMode=preferences.getBoolean("owned-pcm-master-candidate",false);
        stopFixturePlayback(context);preferences.edit().putBoolean("owned-pcm-master-candidate",owned).commit();
        try{
        try(ActivityScenario<MainActivity> scenario=ActivityScenario.launch(new Intent(context,MainActivity.class));ContentHost host=new ContentHost(audio)){
            org.json.JSONObject prep=new org.json.JSONObject().put("source_sha256",hash.toString()).put("cue_in",0).put("bpm",128);
            org.json.JSONObject args=new org.json.JSONObject().put("base",host.base()).put("password","fixture-code").put("server_id","content-server").put("library_id","content-library").put("tracks",new org.json.JSONArray().put("Album/song.mp3")).put("preparations",new org.json.JSONObject().put("Album/song.mp3",prep));
            String token=PrivateLibraryPlayback.prepare(args).getString("token");MediaItem song=PrivateLibraryPlayback.take(token).get(0);DjEngine[] engine=new DjEngine[1];
            java.util.concurrent.CountDownLatch marking=new java.util.concurrent.CountDownLatch(1),checked=new java.util.concurrent.CountDownLatch(1);java.util.concurrent.atomic.AtomicReference<Throwable> failure=new java.util.concurrent.atomic.AtomicReference<>();
            java.util.concurrent.atomic.AtomicReference<Object> period=new java.util.concurrent.atomic.AtomicReference<>();java.util.concurrent.atomic.AtomicReference<Double> gain=new java.util.concurrent.atomic.AtomicReference<>();long[] before=new long[1];float[] fader=new float[1];double[] target=new double[1];
            androidx.media3.common.Player.Listener listener=new androidx.media3.common.Player.Listener(){@Override public void onPlayerError(androidx.media3.common.PlaybackException error){failure.compareAndSet(null,error);marking.countDown();checked.countDown();}};
            try{
                java.util.concurrent.atomic.AtomicBoolean ready=new java.util.concurrent.atomic.AtomicBoolean();long end=android.os.SystemClock.elapsedRealtime()+6000;
                while(!ready.get()&&android.os.SystemClock.elapsedRealtime()<end){scenario.onActivity(a->ready.set(PlaybackService.dj()!=null));if(!ready.get())Thread.sleep(40);}assertTrue(ready.get());
                scenario.onActivity(a->{assertEquals("The fixture must use its explicitly selected audio path",owned,PlaybackService.ownedOutput()!=null);DjEngine e=PlaybackService.dj();engine[0]=e;e.pauseAll();e.decks[0].stop();e.decks[1].stop();e.decks[0].clearMediaItems();e.decks[1].clearMediaItems();e.queue(Collections.singletonList(song),new org.json.JSONObject());e.setFader(0);e.decks[0].addListener(listener);e.decks[0].setMediaItem(song);e.decks[0].createMessage((type,payload)->{
                    try{MediaItem current=e.decks[0].getCurrentMediaItem();period.set(e.decks[0].getCurrentTimeline().getUidOfPeriod(e.decks[0].getCurrentPeriodIndex()));gain.set(StreamLoudness.from(current,-14).gainDb);if(owned)assertNotNull("The owned path must measure the streamed song",gain.get());before[0]=e.decks[0].getCurrentPosition();fader[0]=e.fader;target[0]=PlaybackLoudness.target(current,-14);e.markContent(e.captureContent(0),"Clean");}
                    catch(Throwable error){failure.compareAndSet(null,error);}finally{marking.countDown();}
                }).setLooper(android.os.Looper.getMainLooper()).setPosition(500).send();e.decks[0].prepare();e.play(0);});
                boolean reached=marking.await(20,java.util.concurrent.TimeUnit.SECONDS);java.util.concurrent.atomic.AtomicReference<String> diagnostic=new java.util.concurrent.atomic.AtomicReference<>("");if(!reached)scenario.onActivity(a->{DjEngine e=engine[0];diagnostic.set("message="+e.message+", state="+e.decks[0].getPlaybackState()+", playWhenReady="+e.decks[0].getPlayWhenReady()+", suppression="+e.decks[0].getPlaybackSuppressionReason()+", windowFocus="+a.hasWindowFocus()+", gain="+StreamLoudness.from(e.decks[0].getCurrentMediaItem(),-14).gainDb);});assertTrue("The streamed MP3 must reach its playback marker; "+diagnostic.get(),reached);if(failure.get()!=null)throw new AssertionError("Streamed marking playback marker failed",failure.get());
                java.lang.reflect.Field work=DjEngine.class.getDeclaredField("contentWork");work.setAccessible(true);java.util.concurrent.Future<?> task=(java.util.concurrent.Future<?>)work.get(engine[0]);assertNotNull(task);task.get(10,java.util.concurrent.TimeUnit.SECONDS);InstrumentationRegistry.getInstrumentation().waitForIdleSync();
                scenario.onActivity(a->{DjEngine e=engine[0];e.decks[0].createMessage((type,payload)->{try{
                    MediaItem current=e.decks[0].getCurrentMediaItem();assertEquals("Clean",AdvisoryMediaItem.manual(current));assertEquals(period.get(),e.decks[0].getCurrentTimeline().getUidOfPeriod(e.decks[0].getCurrentPeriodIndex()));assertEquals(gain.get(),StreamLoudness.from(current,-14).gainDb);assertEquals(target[0],PlaybackLoudness.target(current,-14),0);assertEquals(0,DjEngine.preparation(current).getInt("cue_in"));assertEquals(song.localConfiguration,current.localConfiguration);assertEquals(fader[0],e.fader,0);assertTrue(e.decks[0].getCurrentPosition()>=before[0]);assertTrue(e.decks[0].isPlaying());assertFalse(e.contentPending(0));assertEquals(1,host.edits.get());
                }catch(Throwable error){failure.compareAndSet(null,error);}finally{checked.countDown();}}).setLooper(android.os.Looper.getMainLooper()).setPosition(e.decks[0].getCurrentPosition()+250).send();});
                assertTrue("Playback must continue after the confirmed marking",checked.await(10,java.util.concurrent.TimeUnit.SECONDS));if(failure.get()!=null)throw new AssertionError("Streamed marking continuity failed",failure.get());
            }finally{scenario.onActivity(a->{DjEngine e=engine[0];if(e!=null){e.decks[0].removeListener(listener);e.pauseAll();e.decks[0].stop();e.decks[1].stop();e.queue(Collections.emptyList(),new org.json.JSONObject());e.decks[0].clearMediaItems();e.decks[1].clearMediaItems();e.setFader(.5f);}});PrivateLibraryPlayback.discard(token);}
        }
        }finally{try{stopFixturePlayback(context);}finally{SharedPreferences.Editor restore=preferences.edit();if(hadMode)restore.putBoolean("owned-pcm-master-candidate",previousMode);else restore.remove("owned-pcm-master-candidate");restore.commit();}}
    }
    private static void stopFixturePlayback(Context context)throws Exception{
        context.stopService(new Intent(context,PlaybackService.class));java.util.concurrent.atomic.AtomicBoolean retired=new java.util.concurrent.atomic.AtomicBoolean();long until=android.os.SystemClock.elapsedRealtime()+5000;
        while(!retired.get()&&android.os.SystemClock.elapsedRealtime()<until){InstrumentationRegistry.getInstrumentation().runOnMainSync(()->retired.set(PlaybackService.player()==null));if(!retired.get())Thread.sleep(40);}assertTrue("Fixture service must retire before changing its audio mode",retired.get());
    }
    @Test public void streamedContentReceiptAdoptsOnlyMarkingOnTheCapturedLibrarySession()throws Exception{
        Context context=InstrumentationRegistry.getInstrumentation().getTargetContext();
        try(ActivityScenario<MainActivity> scenario=ActivityScenario.launch(new Intent(context,MainActivity.class));ContentHost host=new ContentHost()){
            org.json.JSONObject baseline=new org.json.JSONObject().put("source_sha256",String.join("",Collections.nCopies(64,"a"))).put("cue_in",4).put("bpm",128);
            org.json.JSONObject args=new org.json.JSONObject().put("base",host.base()).put("password","fixture-code").put("server_id","content-server").put("library_id","content-library")
                .put("tracks",new org.json.JSONArray().put("Album/song.mp3")).put("preparations",new org.json.JSONObject().put("Album/song.mp3",baseline));
            String token=PrivateLibraryPlayback.prepare(args).getString("token"),other="";
            try{
                MediaItem original=PrivateLibraryPlayback.take(token).get(0);ContentReviewProtocol.StreamReview review=new ContentReviewProtocol.StreamReview(original);
                ContentReviewProtocol.SavedReview saved=review.save("Explicit");assertEquals("Explicit",saved.label);assertEquals(1,host.edits.get());assertNotNull(host.sent.get());assertFalse(host.sent.get().toString().contains("cue_in"));
                android.os.Bundle extras=new android.os.Bundle(original.mediaMetadata.extras);extras.putString("amp-preparation",new org.json.JSONObject(baseline.toString()).put("cue_in",7).toString());extras.putDouble(StreamLoudness.PROBE_EXTRA,-19);extras.putDouble(PlaybackLoudness.EXTRA,-18);
                MediaItem current=original.buildUpon().setMediaMetadata(original.mediaMetadata.buildUpon().setExtras(extras).build()).build(),adopted=saved.adopt(current);
                assertNotNull(adopted);assertTrue(AdvisoryMediaItem.onlyManualChanged(current,adopted));assertEquals(current.localConfiguration,adopted.localConfiguration);assertEquals("Explicit",AdvisoryMediaItem.manual(adopted));
                assertEquals(7,DjEngine.preparation(adopted).getInt("cue_in"));assertEquals(-19,adopted.mediaMetadata.extras.getDouble(StreamLoudness.PROBE_EXTRA),0);assertEquals(-18,PlaybackLoudness.target(adopted,-14),0);assertFalse(DjEngine.preparation(adopted).has("_amp_sync"));
                assertNull("Do not overwrite another content review",saved.adopt(AdvisoryMediaItem.withManual(current,"Clean")));
                android.os.Bundle changed=new android.os.Bundle(current.mediaMetadata.extras);changed.putString("amp-preparation",new org.json.JSONObject(baseline.toString()).put("source_sha256",String.join("",Collections.nCopies(64,"b"))).toString());
                assertNull("Do not attach marking to changed audio",saved.adopt(current.buildUpon().setMediaMetadata(current.mediaMetadata.buildUpon().setExtras(changed).build()).build()));
                changed.putString("amp-preparation",new org.json.JSONObject(baseline.toString()).put("sync_source_changed",true).toString());
                MediaItem stale=current.buildUpon().setMediaMetadata(current.mediaMetadata.buildUpon().setExtras(changed).build()).build();
                assertNull("A stale source flag must be rechecked at adoption",saved.adopt(stale));assertThrows(IllegalArgumentException.class,()->new ContentReviewProtocol.StreamReview(stale));
                other=PrivateLibraryPlayback.prepare(args).getString("token");assertNull("Another stream session is not this completion's owner",saved.adopt(PrivateLibraryPlayback.take(other).get(0)));
                assertFalse(DjEngine.preparation(original).has("content_advisory"));assertEquals(4,DjEngine.preparation(original).getInt("cue_in"));
                assertThrows(IllegalArgumentException.class,()->new ContentReviewProtocol.StreamReview(MediaItem.fromUri("file:///local.mp3")));
                exerciseContentFailure(scenario,original,saved);
                saved.refreshSession();exerciseContentButtons(scenario,PrivateLibraryPlayback.binding(original).items.get(0),host);
            }finally{PrivateLibraryPlayback.discard(token);if(!other.isEmpty())PrivateLibraryPlayback.discard(other);}
        }
    }
    private static void exerciseContentFailure(ActivityScenario<MainActivity> scenario,MediaItem original,ContentReviewProtocol.SavedReview saved)throws Exception{
        java.util.concurrent.atomic.AtomicBoolean ready=new java.util.concurrent.atomic.AtomicBoolean();long end=android.os.SystemClock.elapsedRealtime()+6000;
        while(!ready.get()&&android.os.SystemClock.elapsedRealtime()<end){scenario.onActivity(a->ready.set(PlaybackService.dj()!=null));if(!ready.get())Thread.sleep(40);}assertTrue(ready.get());
        scenario.onActivity(a->{try{
            DjEngine e=PlaybackService.dj();e.pauseAll();e.decks[0].stop();e.decks[1].stop();org.json.JSONObject rules=new org.json.JSONObject("{\"filters\":[{\"type\":\"Flag\",\"field\":\"AvoidExplicit\",\"value\":true}]}");assertTrue(e.queue(Collections.singletonList(original),rules));
            MediaItem outgoing=policySong("failure-outgoing","Clean");e.decks[0].setMediaItem(outgoing);e.decks[1].setMediaItem(original);e.setFader(.3f);
            android.os.Bundle malformed=new android.os.Bundle(original.mediaMetadata.extras);malformed.putString("amp-preparation","{");e.autoQueue.add(original.buildUpon().setMediaMetadata(original.mediaMetadata.buildUpon().setExtras(malformed).build()).build());
            try{
                for(String field:new String[]{"mixing","reportAutomatic"}){java.lang.reflect.Field f=DjEngine.class.getDeclaredField(field);f.setAccessible(true);f.setBoolean(e,true);}
                java.lang.reflect.Field from=DjEngine.class.getDeclaredField("mixOutgoing");from.setAccessible(true);from.setInt(e,0);e.auto=true;
                java.lang.reflect.Method apply=DjEngine.class.getDeclaredMethod("applyContent",ContentReviewProtocol.SavedReview.class);apply.setAccessible(true);apply.invoke(e,saved);
                assertFalse(e.auto);assertFalse("A saved marking plus metadata failure must cancel the automatic crossfade",e.mixing());assertEquals(0,e.fader,0);assertEquals(outgoing,e.decks[0].getCurrentMediaItem());assertFalse(e.active(1));assertTrue(e.message,e.message.startsWith("Content marking saved; phone metadata could not refresh"));
                java.lang.reflect.Method allowed=DjEngine.class.getDeclaredMethod("contentAllowed",MediaItem.class);allowed.setAccessible(true);assertFalse("Pending receipt must still reject incoming Explicit",(Boolean)allowed.invoke(e,original));
            }finally{e.pauseAll();e.queue(Collections.emptyList(),new org.json.JSONObject());e.decks[0].stop();e.decks[1].stop();e.decks[0].clearMediaItems();e.decks[1].clearMediaItems();e.setFader(.5f);}
        }catch(Exception error){throw new AssertionError(error);}});
        InstrumentationRegistry.getInstrumentation().waitForIdleSync();
    }
    private static void exerciseContentButtons(ActivityScenario<MainActivity> scenario,MediaItem original,ContentHost host)throws Exception{
        DjPanel[] panel=new DjPanel[1];DjEngine[] engine=new DjEngine[1];
        try{
            scenario.onActivity(a->{try{
                DjEngine e=PlaybackService.dj();engine[0]=e;e.pauseAll();e.decks[0].stop();e.decks[1].stop();assertTrue(e.queue(Collections.singletonList(original),new org.json.JSONObject()));e.decks[0].setMediaItem(original);e.destination(0);
                DjEngine.ContentMark stale=e.captureContent(0);e.decks[0].setMediaItem(policySong("changed-before-confirmation","Clean"));e.markContent(stale,"Clean");assertEquals(1,host.edits.get());assertTrue(e.message.contains("selected song changed"));e.decks[0].setMediaItem(original);
                panel[0]=new DjPanel(a,new Appearance(a),e,new DjPanel.Host(){public void effect(int side,int pad){}public void beforeMainPlay(){}public void equalizer(){}});ScrollView scroll=new ScrollView(a);scroll.addView(panel[0]);a.setContentView(scroll);panel[0].refresh();Button mark=panel[0].findViewWithTag("deck-mark-content-0");assertNotNull(mark);assertTrue(mark.isEnabled());assertTrue(mark.performClick());
            }catch(Exception error){throw new AssertionError(error);}});
            androidx.test.uiautomator.UiDevice device=androidx.test.uiautomator.UiDevice.getInstance(InstrumentationRegistry.getInstrumentation());
            androidx.test.uiautomator.UiObject2 cancel=device.wait(androidx.test.uiautomator.Until.findObject(androidx.test.uiautomator.By.res("android:id/button2")),3000);assertNotNull(cancel);cancel.click();InstrumentationRegistry.getInstrumentation().waitForIdleSync();assertEquals("Cancel must not save",1,host.edits.get());
            scenario.onActivity(a->{Button mark=panel[0].findViewWithTag("deck-mark-content-0");assertTrue(mark.performClick());});
            androidx.test.uiautomator.UiObject2 clean=device.wait(androidx.test.uiautomator.Until.findObject(androidx.test.uiautomator.By.text("Clean")),3000);assertNotNull(clean);clean.click();InstrumentationRegistry.getInstrumentation().waitForIdleSync();
            java.lang.reflect.Field work=DjEngine.class.getDeclaredField("contentWork");work.setAccessible(true);java.util.concurrent.Future<?> task=(java.util.concurrent.Future<?>)work.get(engine[0]);assertNotNull(task);task.get(10,java.util.concurrent.TimeUnit.SECONDS);InstrumentationRegistry.getInstrumentation().waitForIdleSync();
            scenario.onActivity(a->{try{
                DjEngine e=engine[0];panel[0].refresh();assertEquals(2,host.edits.get());assertEquals("Clean",host.sent.get().getString("next"));assertEquals("Explicit",host.sent.get().getJSONObject("expected").getJSONObject("extensions").getString("content_advisory"));
                assertEquals("Clean",AdvisoryMediaItem.manual(e.autoQueue.get(0)));assertEquals("Clean",AdvisoryMediaItem.manual(e.requestItems().get(0)));assertEquals(original.localConfiguration,e.decks[0].getCurrentMediaItem().localConfiguration);assertFalse(e.auto);assertFalse(e.active(0));assertFalse(e.contentSaving());assertTrue(e.contentPending(0));assertTrue(e.message,e.message.startsWith("Marked Clean on the server"));
                Button mark=panel[0].findViewWithTag("deck-mark-content-0");assertFalse("Do not queue another review until ready-source adoption",mark.isEnabled());assertEquals("Content · saved",mark.getText().toString());assertThrows(IllegalStateException.class,()->e.captureContent(0));
            }catch(Exception error){throw new AssertionError(error);}});
        }finally{scenario.onActivity(a->{DjEngine e=engine[0];if(e!=null){e.pauseAll();e.queue(Collections.emptyList(),new org.json.JSONObject());e.decks[0].stop();e.decks[1].stop();e.decks[0].clearMediaItems();e.decks[1].clearMediaItems();e.setFader(.5f);}});InstrumentationRegistry.getInstrumentation().waitForIdleSync();}
    }
    private static final class ContentHost implements AutoCloseable{
        final java.net.ServerSocket socket;final Thread thread;
        final java.util.concurrent.atomic.AtomicInteger edits=new java.util.concurrent.atomic.AtomicInteger();
        final java.util.concurrent.atomic.AtomicReference<org.json.JSONObject> sent=new java.util.concurrent.atomic.AtomicReference<>();
        final java.util.concurrent.atomic.AtomicReference<Throwable> failure=new java.util.concurrent.atomic.AtomicReference<>();
        ContentHost()throws Exception{this(new byte[0]);}
        ContentHost(byte[] audio)throws Exception{
            socket=new java.net.ServerSocket(0,8,CastTestAddress.privateAddress());
            thread=new Thread(()->{while(!socket.isClosed())try(java.net.Socket client=socket.accept()){
                client.setSoTimeout(5000);java.io.BufferedReader input=new java.io.BufferedReader(new java.io.InputStreamReader(client.getInputStream(),java.nio.charset.StandardCharsets.UTF_8));String first=input.readLine(),line;int length=0;Set<String> headers=new HashSet<>();
                while((line=input.readLine())!=null&&!line.isEmpty()){headers.add(line.toLowerCase(Locale.ROOT));if(line.toLowerCase(Locale.ROOT).startsWith("content-length:"))length=Integer.parseInt(line.substring(15).trim());}
                org.json.JSONObject body;byte[] media=null;boolean head=first.startsWith("HEAD /api/player/audio?");String status="200 OK",extra="";
                if(first.startsWith("GET /api/status "))body=new org.json.JSONObject("{\"server_id\":\"content-server\",\"station_id\":\"content-station\",\"library_id\":\"content-library\",\"capabilities\":{\"private_audio\":\"library_path_v1\",\"content_review\":1}}");
                else if(head)body=null;
                else if(first.startsWith("GET /api/player/audio?")){
                    body=null;media=audio;
                    for(String header:headers)if(header.startsWith("range: bytes=")){
                        String[] range=header.substring("range: bytes=".length()).split("-",-1);int start=Integer.parseInt(range[0]),last=range.length<2||range[1].isEmpty()?audio.length-1:Math.min(audio.length-1,Integer.parseInt(range[1]));
                        if(start>=audio.length){status="416 Range Not Satisfiable";media=new byte[0];extra="Content-Range: bytes */"+audio.length+"\r\n";}
                        else{assertTrue(start>=0&&last>=start);media=Arrays.copyOfRange(audio,start,last+1);status="206 Partial Content";extra="Content-Range: bytes "+start+"-"+last+"/"+audio.length+"\r\n";}
                    }
                }
                else{
                    assertEquals("POST /api/library/content HTTP/1.1",first);assertTrue(headers.contains("x-amp-password: fixture-code"));assertTrue(headers.contains("x-amp-library: content-library"));assertTrue(headers.contains("x-amp-server: content-server"));assertTrue(length>0&&length<=8192);
                    char[] chars=new char[length];int count=0;while(count<length){int n=input.read(chars,count,length-count);if(n<0)throw new java.io.EOFException();count+=n;}org.json.JSONObject request=new org.json.JSONObject(new String(chars));sent.set(request);edits.incrementAndGet();
                    org.json.JSONObject revision=new org.json.JSONObject().put("library_id","content-library").put("device_id","fixture-server").put("revision",2);
                    body=new org.json.JSONObject().put("version",1).put("server_id","content-server").put("library_id",request.getString("library_id")).put("path",request.getString("path")).put("revision",revision)
                        .put("preparation",new org.json.JSONObject().put("source_sha256",request.getJSONObject("expected").getString("source_sha256")).put("content_advisory",request.getString("next")).put("cue_in",99).put("_amp_sync",new org.json.JSONObject(revision.toString())));
                }
                byte[] bytes=media!=null?media:body==null?new byte[0]:body.toString().getBytes(java.nio.charset.StandardCharsets.UTF_8);
                client.getOutputStream().write(("HTTP/1.1 "+status+"\r\nContent-Type: "+(media!=null||head?"audio/mpeg":"application/json")+"\r\nAccept-Ranges: bytes\r\n"+extra+"Content-Length: "+(head?audio.length:bytes.length)+"\r\nConnection: close\r\n\r\n").getBytes(java.nio.charset.StandardCharsets.US_ASCII));if(!head)client.getOutputStream().write(bytes);
            }catch(Throwable error){if(!socket.isClosed())failure.compareAndSet(null,error);}},"content-review-fixture");thread.start();
        }
        String base(){return "http://"+socket.getInetAddress().getHostAddress()+":"+socket.getLocalPort();}
        public void close()throws Exception{socket.close();thread.join(6000);assertFalse("Content fixture thread must stop",thread.isAlive());assertNull(failure.get());}
    }
    @Test public void contentPolicyIsRecheckedAtStagingReplacementAndRepeatWithoutEditingPlaylist()throws Exception {
        Context context=InstrumentationRegistry.getInstrumentation().getTargetContext();
        org.json.JSONObject rules=new org.json.JSONObject("{\"smart\":true,\"filters\":[{\"type\":\"Flag\",\"field\":\"AvoidExplicit\",\"value\":true}]}");
        MediaItem explicit=policySong("admission-explicit","Explicit"),clean=policySong("admission-clean","Clean"),current=policySong("admission-current","Clean");
        String originalRules=rules.toString();
        try(ActivityScenario<MainActivity> scenario=ActivityScenario.launch(new Intent(context,MainActivity.class))){
            java.util.concurrent.atomic.AtomicBoolean ready=new java.util.concurrent.atomic.AtomicBoolean();long end=android.os.SystemClock.elapsedRealtime()+6000;
            while(!ready.get()&&android.os.SystemClock.elapsedRealtime()<end){scenario.onActivity(a->ready.set(PlaybackService.dj()!=null));if(!ready.get())Thread.sleep(40);}
            assertTrue("DJ service must connect",ready.get());
            scenario.onActivity(a->{try{
                DjEngine e=PlaybackService.dj();e.pauseAll();assertTrue(e.queue(Arrays.asList(explicit,clean),rules));e.decks[0].setMediaItem(current);e.decks[1].clearMediaItems();e.setFader(0);
                try{
                    assertEquals(clean,DjLogic.replacement(context,current,Arrays.asList(explicit,clean),rules,Collections.emptyList(),Collections.singletonList(current)));
                    java.lang.reflect.Method prepare=DjEngine.class.getDeclaredMethod("prepareAutoDeck",int.class);prepare.setAccessible(true);
                    assertTrue((Boolean)prepare.invoke(e,1));assertEquals("admission-clean",e.decks[1].getCurrentMediaItem().mediaId);assertEquals(current,e.decks[0].getCurrentMediaItem());assertFalse(e.auto);assertFalse(e.active(0));assertFalse(e.active(1));
                    e.decks[1].clearMediaItems();
                    java.lang.reflect.Method refill=DjEngine.class.getDeclaredMethod("refillAuto");refill.setAccessible(true);assertTrue((Boolean)refill.invoke(e));
                    assertEquals(Collections.singletonList(clean),e.autoQueue);assertEquals(originalRules,rules.toString());assertEquals(2,e.requestItems().size());
                    assertTrue("Admission must not create a saved exclusion",e.requestItems().contains(explicit));
                    e.autoQueue.clear();e.autoQueue.add(explicit);
                    assertTrue("Policy-exhausted pending songs must use the existing repeat policy",(Boolean)prepare.invoke(e,1));
                    assertEquals("admission-clean",e.decks[1].getCurrentMediaItem().mediaId);assertEquals(Collections.singletonList(clean),e.autoQueue);
                    MediaItem later=policySong("admission-later","Clean");e.autoQueue.clear();e.autoQueue.add(clean);e.autoQueue.add(later);
                    e.decks[1].setMediaItem(AdvisoryMediaItem.withManual(clean,"Explicit"));
                    assertTrue("A stale clean queue entry must not trap selection on its explicit loaded copy",(Boolean)prepare.invoke(e,1));
                    assertEquals(later.mediaId,e.decks[1].getCurrentMediaItem().mediaId);
                    e.decks[1].setMediaItem(explicit);e.auto=true;
                    java.lang.reflect.Method begin=DjEngine.class.getDeclaredMethod("beginMixTo",int.class,int.class);begin.setAccessible(true);begin.invoke(e,0,1);
                    assertFalse("Boundary refusal must be terminal rather than retry forever",e.auto);assertFalse(e.mixing());assertEquals(current,e.decks[0].getCurrentMediaItem());assertFalse(e.active(1));
                }finally{e.pauseAll();e.queue(Collections.singletonList(current),new org.json.JSONObject());e.autoQueue.clear();e.decks[0].clearMediaItems();e.decks[1].clearMediaItems();e.setFader(.5f);}
            }catch(Exception error){throw new AssertionError(error);}});
        }
    }
    private static MediaItem policySong(String id,String label)throws Exception{
        android.os.Bundle extras=new android.os.Bundle();extras.putString("amp-preparation",new org.json.JSONObject().put("content_advisory",label).toString());
        return new MediaItem.Builder().setMediaId(id).setUri("file:///"+id+".wav").setMediaMetadata(new androidx.media3.common.MediaMetadata.Builder().setTitle(id).setExtras(extras).build()).build();
    }
    @Test public void manualDjCanReceiveARequestWithoutStartingAutoMixOrChangingItsDeck()throws Exception {
        Context context=InstrumentationRegistry.getInstrumentation().getTargetContext();
        MediaItem current=new MediaItem.Builder().setMediaId("manual-request-current").setUri("file:///manual-current.wav").build();
        MediaItem requested=new MediaItem.Builder().setMediaId("manual-request-next").setUri("file:///manual-next.wav").build();
        try(ActivityScenario<MainActivity> scenario=ActivityScenario.launch(new Intent(context,MainActivity.class))){
            java.util.concurrent.atomic.AtomicBoolean ready=new java.util.concurrent.atomic.AtomicBoolean();
            long end=android.os.SystemClock.elapsedRealtime()+6000;
            while(!ready.get()&&android.os.SystemClock.elapsedRealtime()<end){scenario.onActivity(a->ready.set(PlaybackService.dj()!=null));if(!ready.get())Thread.sleep(40);}
            assertTrue("DJ service must connect",ready.get());
            scenario.onActivity(a->{try{
                DjEngine e=PlaybackService.dj();e.pauseAll();assertTrue(e.queue(Collections.singletonList(current),new org.json.JSONObject()));
                java.lang.reflect.Field source=DjEngine.class.getDeclaredField("autoSource"),cursor=DjEngine.class.getDeclaredField("nextAuto");source.setAccessible(true);cursor.setAccessible(true);
                e.autoQueue.clear();((List<?>)source.get(e)).clear();cursor.setInt(e,7);e.decks[0].setMediaItem(current);e.setFader(.3f);
                try {
                    assertTrue(e.message,e.requestChecked(requested,5));assertEquals(1,e.autoQueue.size());assertEquals(requested,e.autoQueue.get(0));assertEquals(0,cursor.getInt(e));
                    assertFalse("A request must not enable Auto Mix",e.auto);assertFalse(e.active(0));assertFalse(e.active(1));assertEquals(current,e.decks[0].getCurrentMediaItem());assertEquals(.3f,e.fader,0f);assertTrue(e.requestItems().isEmpty());
                    assertFalse(e.requestChecked(requested,5));assertEquals(1,e.autoQueue.size());
                } finally {e.pauseAll();e.queue(Collections.singletonList(current),new org.json.JSONObject());e.autoQueue.clear();((List<?>)source.get(e)).clear();e.decks[0].clearMediaItems();e.decks[1].clearMediaItems();e.setFader(.5f);}
            }catch(Exception error){throw new RuntimeException(error);}});
        }
    }
    @Test public void mixStyleButtonsChangeUpcomingEnergyWithoutChangingTransport()throws Exception {
        Context context=InstrumentationRegistry.getInstrumentation().getTargetContext();
        Intent intent=new Intent(context,MainActivity.class).putExtra("module","AMP DJ").putExtra("phone-ui",true);
        SharedPreferences details=context.getSharedPreferences("phone-track-details",0);
        MediaItem current=new MediaItem.Builder().setMediaId("style-current").setUri("file:///style-current.wav").build(),low=new MediaItem.Builder().setMediaId("style-low").setUri("file:///style-low.wav").build(),high=new MediaItem.Builder().setMediaId("style-high").setUri("file:///style-high.wav").build();
        details.edit().putFloat(current.mediaId+":energy",.5f).putFloat(low.mediaId+":energy",.2f).putFloat(high.mediaId+":energy",.8f).commit();
        org.json.JSONObject rules=new org.json.JSONObject().put("name","Style fixture").put("style","Chill");
        try(ActivityScenario<MainActivity> scenario=ActivityScenario.launch(intent)){
            scenario.onActivity(a->{try{
                DjEngine e=PlaybackService.dj();assertNotNull(e);e.pauseAll();assertTrue(e.queue(Arrays.asList(low,high),rules));e.decks[0].setMediaItem(current);e.setFader(.25f);
                DjPanel panel=new DjPanel(a,new Appearance(a),e,new DjPanel.Host(){public void effect(int s,int p){}public void beforeMainPlay(){}public void equalizer(){}});
                assertEquals(3,tags(panel,"dj-mix-style-"));assertTrue(panel.findViewWithTag("dj-mix-style-Chill").isSelected());
                java.lang.reflect.Method plan=DjEngine.class.getDeclaredMethod("planAuto",int.class,int.class);plan.setAccessible(true);
                assertTrue(panel.findViewWithTag("dj-mix-style-Hype").performClick());plan.invoke(e,0,1);assertEquals(high,e.autoQueue.get(0));
                assertEquals("Chill",rules.getString("style"));assertEquals("Style fixture",e.playlistName());assertFalse(e.auto);assertFalse(e.active(0));assertFalse(e.active(1));assertEquals(.25f,e.fader,0f);assertEquals(current,e.decks[0].getCurrentMediaItem());
                assertTrue(panel.findViewWithTag("dj-mix-style-Chill").performClick());plan.invoke(e,0,1);assertEquals(low,e.autoQueue.get(0));
                assertTrue(panel.findViewWithTag("dj-mix-style-Steady").performClick());assertEquals("Steady",e.mixStyle());
                // A new source must use its own rules, not the previous session override.
                assertTrue(e.queue(Arrays.asList(low,high),rules));assertEquals("Chill",e.mixStyle());
                assertTrue(e.queue(Arrays.asList(high,low,high),rules));java.lang.reflect.Field cursor=DjEngine.class.getDeclaredField("nextAuto");cursor.setAccessible(true);cursor.setInt(e,1);e.mixStyle("Hype");plan.invoke(e,0,1);assertEquals("Keep the played prefix when a song occurs again later",high,e.autoQueue.get(0));assertEquals(high,e.autoQueue.get(1));assertEquals(low,e.autoQueue.get(2));
                org.json.JSONObject ramp=new org.json.JSONObject(rules.toString()).put("smart",true).put("energy",.2).put("energy_progression",new org.json.JSONObject().put("target",.9).put("transitions",4));
                assertTrue(e.queue(Arrays.asList(low,high),ramp));e.mixStyle("Hype");plan.invoke(e,0,1);assertEquals("Keep the explicit ramp's planned order",low,e.autoQueue.get(0));
                assertNotNull("Unknown outgoing energy must use the shared unknown-data policy, not make every cost NaN",DjLogic.replacement(context,null,Arrays.asList(low,high),new org.json.JSONObject().put("style","Hype"),Collections.emptyList(),Collections.emptyList()));
                android.os.Bundle unknown=new android.os.Bundle();unknown.putString("amp-preparation",new org.json.JSONObject().put("energy",.8).put("perceptual_energy",org.json.JSONObject.NULL).toString());
                MediaItem uncertain=new MediaItem.Builder().setMediaId("style-unknown-measurement").setUri("file:///unknown.wav").setMediaMetadata(new androidx.media3.common.MediaMetadata.Builder().setExtras(unknown).build()).build();
                assertTrue("A missing normalized score cannot silently become legacy loudness",Double.isNaN(PhonePlaylists.knownEnergy(context,uncertain)));
                android.os.Bundle metadata=new android.os.Bundle();metadata.putString("amp-preparation",new org.json.JSONObject().put("cue_out",120).put("manual_cues",new org.json.JSONArray().put(new org.json.JSONObject().put("kind","drop").put("seconds",24))).toString());
                MediaItem sameSong=high.buildUpon().setMediaMetadata(new androidx.media3.common.MediaMetadata.Builder().setExtras(metadata).build()).build();
                assertTrue(e.queue(Collections.singletonList(sameSong),new org.json.JSONObject().put("style","Steady")));e.load(1,sameSong,0);assertEquals(0,e.loadedEntry[1]);e.mixStyle("Hype");
                java.lang.reflect.Method prepare=DjEngine.class.getDeclaredMethod("prepareAutoDeck",int.class);prepare.setAccessible(true);prepare.invoke(e,1);assertEquals("Retarget an already preloaded song to its marked drop",24000,e.loadedEntry[1]);assertFalse(e.active(1));assertEquals(.25f,e.fader,0f);assertEquals(current,e.decks[0].getCurrentMediaItem());
                e.decks[0].clearMediaItems();e.decks[1].clearMediaItems();
            }catch(Exception error){throw new AssertionError(error);}});
        }finally{details.edit().remove(current.mediaId+":energy").remove(low.mediaId+":energy").remove(high.mediaId+":energy").commit();}
    }
    @Test public void explicitPlaylistStartsAutoButQueueStagingStaysManual()throws Exception {
        Context context=InstrumentationRegistry.getInstrumentation().getTargetContext();
        java.io.File source=OwnedMixerSettingsDeviceTest.input(context);
        try(java.io.RandomAccessFile wave=new java.io.RandomAccessFile(source,"rw")){int bytes=96000*30;wave.setLength(44L+bytes);wave.seek(4);wave.writeInt(Integer.reverseBytes(36+bytes));wave.seek(40);wave.writeInt(Integer.reverseBytes(bytes));}
        List<MediaItem> items=Arrays.asList(new MediaItem.Builder().setMediaId("handoff-one").setUri(android.net.Uri.fromFile(source)).build(),new MediaItem.Builder().setMediaId("handoff-two").setUri(android.net.Uri.fromFile(source)).build());
        org.json.JSONObject rules=new org.json.JSONObject().put("name","Handoff fixture").put("style","hype").put("smart",true).put("fallback","relax_recent");
        try(ActivityScenario<MainActivity> scenario=ActivityScenario.launch(new Intent(context,MainActivity.class).putExtra("module","AMP DJ"))){
            scenario.onActivity(a->{DjEngine e=PlaybackService.dj();assertNotNull(e);e.pauseAll();e.setFader(1);float master=e.decks[1].getVolume();assertTrue(e.queue(items,rules));assertFalse("Queue staging must remain manual",e.auto);assertFalse(e.active(0));assertFalse(e.active(1));assertTrue(e.startPlaylist(items,rules));assertTrue(e.auto);assertEquals("Handoff fixture",e.playlistName());assertFalse(e.playlistStreamed());assertTrue(e.active(0));assertEquals(0f,e.fader,0f);assertEquals(master,e.decks[0].getVolume(),.0001f);assertTrue("Keep the playlist repeat rules",e.playerRepeats());assertFalse(e.startPlaylist(Collections.emptyList(),rules));assertTrue("An empty selection must keep the running playlist",e.auto);assertEquals(2,e.autoQueue.size());e.auto(false);e.load(1,items.get(1),0);e.play(1);e.setFader(.8f);assertTrue(e.active(0));assertTrue(e.active(1));assertTrue(e.startPlaylist(items,rules));assertTrue("Keep the audible B deck",e.active(1));assertFalse(e.active(0));assertEquals(1f,e.fader,0f);e.auto(false);e.setFader(0);assertTrue(e.active(1));assertEquals(0f,e.decks[1].getVolume(),.0001f);assertTrue(e.startPlaylist(items,rules));assertEquals("An already playing B must not stay muted by the old A fader",1f,e.fader,0f);assertEquals(master,e.decks[1].getVolume(),.0001f);e.auto(false);e.pauseAll();for(androidx.media3.exoplayer.ExoPlayer deck:e.decks){deck.stop();deck.clearMediaItems();}});
        }finally{source.delete();}
    }
    @Test(timeout=60000) public void heldSectionReturnsToStartRepeatsAndTapReleases()throws Exception {
        Context context=InstrumentationRegistry.getInstrumentation().getTargetContext();java.io.File source=OwnedMixerSettingsDeviceTest.input(context);
        // ActivityScenario waits for a UI turn; a two-second clip can end before
        // a busy emulator reaches the hold action. Keep real playback available.
        try(java.io.RandomAccessFile wave=new java.io.RandomAccessFile(source,"rw")){int bytes=96000*30;wave.setLength(44L+bytes);wave.seek(4);wave.writeInt(Integer.reverseBytes(36+bytes));wave.seek(40);wave.writeInt(Integer.reverseBytes(bytes));}

        Intent intent=new Intent(context,MainActivity.class).putExtra("module","AMP DJ").putExtra("phone-ui",true).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
        final long[] position={0};final boolean[] playing={false};final androidx.media3.common.Player.Listener[] observerRef={null};
        try(ActivityScenario<MainActivity> scenario=ActivityScenario.launch(intent)){
            long ready=android.os.SystemClock.elapsedRealtime()+6000;while(PlaybackService.dj()==null&&android.os.SystemClock.elapsedRealtime()<ready)Thread.sleep(30);
            scenario.onActivity(a->{DjEngine e=PlaybackService.dj();assertNotNull(e);e.auto(false);e.pauseAll();e.stop(0);e.setFader(0);e.load(0,new MediaItem.Builder().setMediaId("qa-section-loop").setUri(android.net.Uri.fromFile(source)).build(),0);e.play(0);});
            long deadline=android.os.SystemClock.elapsedRealtime()+6000;do{scenario.onActivity(a->position[0]=PlaybackService.dj().decks[0].getCurrentPosition());if(position[0]>200)break;Thread.sleep(20);}while(android.os.SystemClock.elapsedRealtime()<deadline);assertTrue(position[0]>200);
            final long[] loopStart={0},loopSpan={0};
            java.util.concurrent.atomic.AtomicInteger returns=new java.util.concurrent.atomic.AtomicInteger();
            androidx.media3.common.Player.Listener loopObserver=new androidx.media3.common.Player.Listener(){
                @Override public void onPositionDiscontinuity(androidx.media3.common.Player.PositionInfo oldPosition,androidx.media3.common.Player.PositionInfo newPosition,int reason){
                    if(reason==androidx.media3.common.Player.DISCONTINUITY_REASON_SEEK&&newPosition.positionMs<=loopStart[0]+50&&oldPosition.positionMs>=loopStart[0]+loopSpan[0]-100&&oldPosition.positionMs>newPosition.positionMs+100)returns.incrementAndGet();
                }
            };
            scenario.onActivity(a->{loopStart[0]=PlaybackService.dj().decks[0].getCurrentPosition();PlaybackService.dj().holdLoop(0);});Thread.sleep(450);
            scenario.onActivity(a->{DjEngine e=PlaybackService.dj();loopSpan[0]=e.decks[0].getCurrentPosition()-loopStart[0];observerRef[0]=loopObserver;e.decks[0].addListener(loopObserver);e.releaseLoop(0);assertTrue(e.message+" position="+e.decks[0].getCurrentPosition(),e.sectionLoopActive(0));});
            // Observe the actual seek events: sampling UI turns can repeatedly
            // land at the same point of a short loop on a loaded emulator.
            deadline=android.os.SystemClock.elapsedRealtime()+3*loopSpan[0]+6000;
            while(returns.get()<4&&android.os.SystemClock.elapsedRealtime()<deadline)Thread.sleep(25);
            assertTrue("Initial return plus three real loop-end seeks: "+returns.get(),returns.get()>=4);
            scenario.onActivity(a->{DjEngine e=PlaybackService.dj();playing[0]=e.decks[0].getPlayWhenReady()&&e.decks[0].getPlayerError()==null;e.decks[0].removeListener(loopObserver);e.holdLoop(0);assertFalse(e.sectionLoopActive(0));});
            // Releasing near the loop start can require the entire captured span
            // before passing its end; a fixed three-second limit is not sufficient.
            assertTrue("Loop keeps play intent and has no decoder error",playing[0]);deadline=android.os.SystemClock.elapsedRealtime()+loopSpan[0]+3000;
            do{scenario.onActivity(a->position[0]=PlaybackService.dj().decks[0].getCurrentPosition());if(position[0]>loopStart[0]+loopSpan[0]+50)break;Thread.sleep(25);}while(android.os.SystemClock.elapsedRealtime()<deadline);
            assertTrue("After tap playback passes the captured loop end: at="+position[0]+" start="+loopStart[0]+" span="+loopSpan[0],position[0]>loopStart[0]+loopSpan[0]+50);
        }finally{InstrumentationRegistry.getInstrumentation().runOnMainSync(()->{DjEngine e=PlaybackService.existingDj();if(e!=null){if(observerRef[0]!=null)e.decks[0].removeListener(observerRef[0]);e.cancelSectionLoop(0);e.pauseAll();e.decks[0].clearMediaItems();}});assertTrue(source.delete());}
    }
    @Test public void dislikeButtonSavesSmartExclusionWithoutDeletingTheSong()throws Exception {
        Context context=InstrumentationRegistry.getInstrumentation().getTargetContext();
        android.content.SharedPreferences prefs=context.getSharedPreferences("phone-playlists",0);String previous=prefs.getString("lists",null);
        java.io.File song=java.io.File.createTempFile("dislike-kept-",".mp3",context.getCacheDir());
        Intent intent=new Intent(context,MainActivity.class).putExtra("module","AMP DJ").putExtra("phone-ui",true).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
        try(ActivityScenario<MainActivity> scenario=ActivityScenario.launch(intent)){
            long end=android.os.SystemClock.elapsedRealtime()+6000;while(PlaybackService.dj()==null&&android.os.SystemClock.elapsedRealtime()<end)Thread.sleep(40);
            scenario.onActivity(activity->{try{
                org.json.JSONObject list=new org.json.JSONObject().put("id","qa-dislike-only").put("name","EDM fixture").put("smart",true).put("sources",new org.json.JSONArray().put("all"));PhonePlaylists.save(activity,list);
                MediaItem item=new MediaItem.Builder().setMediaId("qa-dislike-song").setUri(android.net.Uri.fromFile(song)).build();DjEngine engine=PlaybackService.dj();engine.auto(false);engine.pauseAll();engine.queue(Collections.singletonList(item),list);engine.setFader(0);engine.destination=0;engine.decks[0].setMediaItem(item);
                DjPanel panel=new DjPanel(activity,new Appearance(activity),engine,new DjPanel.Host(){public void effect(int side,int pad){}public void beforeMainPlay(){}public void equalizer(){}});
                View dislike=panel.findViewWithTag("deck-dislike-0");assertNotNull(dislike);assertTrue(dislike.performClick());assertTrue(song.isFile());assertTrue(engine.autoQueue.isEmpty());assertFalse(engine.decks[0].getPlayWhenReady());
                org.json.JSONArray saved=PhonePlaylists.local(activity);boolean excluded=false;for(int n=0;n<saved.length();n++)if("qa-dislike-only".equals(saved.getJSONObject(n).optString("id")))excluded=PhoneSmartRules.contains(saved.getJSONObject(n).optJSONArray("excluded"),item.mediaId);assertTrue("Exclusion survives reading saved playlists",excluded);
                engine.decks[0].clearMediaItems();
            }catch(Exception error){throw new AssertionError(error);}});
        }finally{android.content.SharedPreferences.Editor edit=prefs.edit();if(previous==null)edit.remove("lists");else edit.putString("lists",previous);edit.commit();assertTrue(song.delete());}
    }
    private int tags(View view,String prefix){int count=view.getTag() instanceof String&&((String)view.getTag()).startsWith(prefix)?1:0;if(view instanceof ViewGroup)for(int i=0;i<((ViewGroup)view).getChildCount();i++)count+=tags(((ViewGroup)view).getChildAt(i),prefix);return count;}
    @Test public void distinctHotCueAndSamplerBanksAndQueuedSongsRemainLoadable()throws Exception {
        Context context=InstrumentationRegistry.getInstrumentation().getTargetContext();
        Intent intent=new Intent(context,MainActivity.class).putExtra("module","AMP DJ").putExtra("phone-ui",true).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
        try(ActivityScenario<MainActivity> scenario=ActivityScenario.launch(intent)){
            long end=android.os.SystemClock.elapsedRealtime()+6000;while(PlaybackService.dj()==null&&android.os.SystemClock.elapsedRealtime()<end)Thread.sleep(40);
            scenario.onActivity(activity->{try{
                DjEngine engine=PlaybackService.dj();assertNotNull(engine);
                DjPanel panel=new DjPanel(activity,new Appearance(activity),engine,new DjPanel.Host(){public void effect(int side,int pad){}public void beforeMainPlay(){}public void equalizer(){}});
                assertEquals("Visible dislike for each displayed phone deck",activity.getResources().getConfiguration().screenWidthDp>=700?2:1,tags(panel,"deck-dislike-"));
                assertEquals("One hot-cue bank",1,tags(panel,"dj-hot-cue-bank"));assertEquals("Eight actual hot cues",8,tags(panel,"dj-hot-cue-" )-1);
                assertEquals("One sampler bank",1,tags(panel,"dj-sampler-bank"));assertEquals("Nine sampler pads",9,tags(panel,"dj-sample-"));
                View cueBank=panel.findViewWithTag("dj-hot-cue-bank"),sampleBank=panel.findViewWithTag("dj-sampler-bank");
                Button cues=panel.findViewWithTag("dj-pad-bank-cues"),samples=panel.findViewWithTag("dj-pad-bank-sampler");
                assertEquals(View.VISIBLE,cueBank.getVisibility());assertEquals(View.GONE,sampleBank.getVisibility());assertTrue(cues.isSelected());
                boolean aPlaying=engine.decks[0].getPlayWhenReady(),bPlaying=engine.decks[1].getPlayWhenReady();float crossfader=engine.fader;
                Object cuePad=panel.findViewWithTag("dj-hot-cue-0"),samplePad=panel.findViewWithTag("dj-sample-0");
                assertTrue(samples.performClick());assertEquals(View.GONE,cueBank.getVisibility());assertEquals(View.VISIBLE,sampleBank.getVisibility());assertTrue(samples.isSelected());
                assertTrue(cues.performClick());assertEquals(View.VISIBLE,cueBank.getVisibility());assertEquals(View.GONE,sampleBank.getVisibility());
                assertSame(cuePad,panel.findViewWithTag("dj-hot-cue-0"));assertSame(samplePad,panel.findViewWithTag("dj-sample-0"));
                assertEquals(aPlaying,engine.decks[0].getPlayWhenReady());assertEquals(bPlaying,engine.decks[1].getPlayWhenReady());assertEquals(crossfader,engine.fader,0);
                List<MediaItem> prior=new ArrayList<>(engine.autoQueue);MediaItem queued=new MediaItem.Builder().setMediaId("load-regression-queued").setUri("file:///not-played.mp3").setMediaMetadata(new androidx.media3.common.MediaMetadata.Builder().setTitle("Queued song").build()).build();
                try{engine.autoQueue.add(queued);java.lang.reflect.Method method=DjPanel.class.getDeclaredMethod("stationAndPhoneSongs");method.setAccessible(true);List<?> songs=(List<?>)method.invoke(panel);assertTrue("Load must include the current DJ playlist, even when not downloaded",songs.contains(queued));}finally{engine.autoQueue.clear();engine.autoQueue.addAll(prior);}
            }catch(Exception error){throw new AssertionError(error);}});
        }
    }
}
