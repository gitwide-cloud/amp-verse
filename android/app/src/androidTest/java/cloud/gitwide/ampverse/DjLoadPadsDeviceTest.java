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
                List<MediaItem> prior=new ArrayList<>(engine.autoQueue);MediaItem queued=new MediaItem.Builder().setMediaId("load-regression-queued").setUri("file:///not-played.mp3").setMediaMetadata(new androidx.media3.common.MediaMetadata.Builder().setTitle("Queued song").build()).build();
                try{engine.autoQueue.add(queued);java.lang.reflect.Method method=DjPanel.class.getDeclaredMethod("stationAndPhoneSongs");method.setAccessible(true);List<?> songs=(List<?>)method.invoke(panel);assertTrue("Load must include the current DJ playlist, even when not downloaded",songs.contains(queued));}finally{engine.autoQueue.clear();engine.autoQueue.addAll(prior);}
            }catch(Exception error){throw new AssertionError(error);}});
        }
    }
}
