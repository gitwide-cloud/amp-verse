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
    @Test public void heldSectionReturnsToStartRepeatsAndTapReleases()throws Exception {
        Context context=InstrumentationRegistry.getInstrumentation().getTargetContext();java.io.File source=OwnedMixerSettingsDeviceTest.input(context);
        // ActivityScenario waits for a UI turn; a two-second clip can end before
        // a busy emulator reaches the hold action. Keep real playback available.
        try(java.io.RandomAccessFile wave=new java.io.RandomAccessFile(source,"rw")){int bytes=96000*30;wave.setLength(44L+bytes);wave.seek(4);wave.writeInt(Integer.reverseBytes(36+bytes));wave.seek(40);wave.writeInt(Integer.reverseBytes(bytes));}

        Intent intent=new Intent(context,MainActivity.class).putExtra("module","AMP DJ").putExtra("phone-ui",true).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
        final long[] position={0};final boolean[] playing={false};
        try(ActivityScenario<MainActivity> scenario=ActivityScenario.launch(intent)){
            long ready=android.os.SystemClock.elapsedRealtime()+6000;while(PlaybackService.dj()==null&&android.os.SystemClock.elapsedRealtime()<ready)Thread.sleep(30);
            scenario.onActivity(a->{DjEngine e=PlaybackService.dj();assertNotNull(e);e.auto(false);e.pauseAll();e.stop(0);e.setFader(0);e.load(0,new MediaItem.Builder().setMediaId("qa-section-loop").setUri(android.net.Uri.fromFile(source)).build(),0);e.play(0);});
            long deadline=android.os.SystemClock.elapsedRealtime()+6000;do{scenario.onActivity(a->position[0]=PlaybackService.dj().decks[0].getCurrentPosition());if(position[0]>200)break;Thread.sleep(20);}while(android.os.SystemClock.elapsedRealtime()<deadline);assertTrue(position[0]>200);
            final long[] loopStart={0},loopSpan={0};scenario.onActivity(a->{loopStart[0]=PlaybackService.dj().decks[0].getCurrentPosition();PlaybackService.dj().holdLoop(0);});Thread.sleep(450);scenario.onActivity(a->{loopSpan[0]=PlaybackService.dj().decks[0].getCurrentPosition()-loopStart[0];PlaybackService.dj().releaseLoop(0);assertTrue(PlaybackService.dj().message+" position="+PlaybackService.dj().decks[0].getCurrentPosition(),PlaybackService.dj().sectionLoopActive(0));});
            int wraps=0;long previous=Long.MAX_VALUE;deadline=android.os.SystemClock.elapsedRealtime()+3*loopSpan[0]+3000;
            while(wraps<3&&android.os.SystemClock.elapsedRealtime()<deadline){scenario.onActivity(a->{position[0]=PlaybackService.dj().decks[0].getCurrentPosition();playing[0]=PlaybackService.dj().decks[0].getPlayWhenReady()&&PlaybackService.dj().decks[0].getPlayerError()==null;});if(previous!=Long.MAX_VALUE&&position[0]+100<previous)wraps++;previous=position[0];Thread.sleep(25);}
            assertEquals("Actual player crosses loop end repeatedly",3,wraps);assertTrue("Loop keeps play intent and has no decoder error",playing[0]);scenario.onActivity(a->{PlaybackService.dj().holdLoop(0);assertFalse(PlaybackService.dj().sectionLoopActive(0));});deadline=android.os.SystemClock.elapsedRealtime()+3000;do{scenario.onActivity(a->position[0]=PlaybackService.dj().decks[0].getCurrentPosition());if(position[0]>loopStart[0]+loopSpan[0]+50)break;Thread.sleep(25);}while(android.os.SystemClock.elapsedRealtime()<deadline);assertTrue("After tap playback passes the captured loop end",position[0]>loopStart[0]+loopSpan[0]+50);
        }finally{InstrumentationRegistry.getInstrumentation().runOnMainSync(()->{DjEngine e=PlaybackService.existingDj();if(e!=null){e.cancelSectionLoop(0);e.pauseAll();e.decks[0].clearMediaItems();}});assertTrue(source.delete());}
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
