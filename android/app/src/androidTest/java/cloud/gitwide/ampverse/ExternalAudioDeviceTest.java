package cloud.gitwide.ampverse;
import android.content.*;
import android.content.pm.PackageManager;
import android.net.Uri;
import androidx.media3.common.Player;
import androidx.test.ext.junit.runners.AndroidJUnit4;
import androidx.test.platform.app.InstrumentationRegistry;
import org.junit.Test;
import org.junit.runner.RunWith;
import static org.junit.Assert.*;

@RunWith(AndroidJUnit4.class)
public class ExternalAudioDeviceTest {
    private final android.app.Instrumentation instrumentation=InstrumentationRegistry.getInstrumentation();
    private final Context context=instrumentation.getTargetContext();
    private Intent audio(Uri uri){return new Intent(Intent.ACTION_VIEW).setDataAndType(uri,"audio/wav").addFlags(Intent.FLAG_ACTIVITY_NEW_TASK|Intent.FLAG_GRANT_READ_URI_PERMISSION);}
    @Test public void resolverAdvertisesMusicAndAudioButNotArbitraryLinks(){
        PackageManager pm=context.getPackageManager();
        assertNotNull(pm.resolveActivity(audio(Uri.parse("content://media/external/audio/media/1")).setPackage(context.getPackageName()),PackageManager.MATCH_DEFAULT_ONLY));
        assertNotNull(pm.resolveActivity(new Intent(Intent.ACTION_MAIN).addCategory(Intent.CATEGORY_APP_MUSIC).setPackage(context.getPackageName()),PackageManager.MATCH_DEFAULT_ONLY));
        assertNull(pm.resolveActivity(new Intent(Intent.ACTION_VIEW).setDataAndType(Uri.parse("https://example.org/song.mp3"),"audio/mpeg").setPackage(context.getPackageName()),PackageManager.MATCH_DEFAULT_ONLY));
        assertFalse(ExternalAudio.accepts(new Intent(Intent.ACTION_VIEW).setDataAndType(Uri.parse("content://media/a"),"text/plain")));
    }
    @Test public void openWithPlaysAcrossBackgroundAndKeepsLibrary()throws Exception{
        verifyOpenWithAcrossBackground();
    }
    @Test public void repeatedColdOpenWithKeepsPlayingAfterInvalidRequests()throws Exception{
        String endpoint=InstrumentationRegistry.getArguments().getString("amp_server","");
        org.junit.Assume.assumeTrue("Disposable native fixture required",!endpoint.isEmpty());
        assertEquals("http://127.0.0.1:28987",endpoint);
        for(int cycle=0;cycle<3;cycle++){
            finishReceiverAndStopService();
            try{verifyOpenWithAcrossBackground();}finally{finishReceiverAndStopService();}
        }
    }
    private void finishReceiverAndStopService()throws Exception{
        instrumentation.runOnMainSync(()->{
            java.util.Set<android.app.Activity> activities=new java.util.HashSet<>();
            for(androidx.test.runner.lifecycle.Stage stage:new androidx.test.runner.lifecycle.Stage[]{androidx.test.runner.lifecycle.Stage.RESUMED,androidx.test.runner.lifecycle.Stage.STARTED,androidx.test.runner.lifecycle.Stage.PAUSED,androidx.test.runner.lifecycle.Stage.STOPPED})
                activities.addAll(androidx.test.runner.lifecycle.ActivityLifecycleMonitorRegistry.getInstance().getActivitiesInStage(stage));
            for(android.app.Activity activity:activities)if(activity instanceof MainActivity)activity.finish();
        });
        instrumentation.waitForIdleSync();context.stopService(new Intent(context,PlaybackService.class));
        long deadline=android.os.SystemClock.elapsedRealtime()+8000;boolean[] stopped={false};
        do{instrumentation.runOnMainSync(()->stopped[0]=PlaybackService.player()==null);if(stopped[0])return;Thread.sleep(30);}while(android.os.SystemClock.elapsedRealtime()<deadline);
        fail("Playback service did not retire between cold-open cases");
    }
    private void verifyOpenWithAcrossBackground()throws Exception{
        Uri uri=Uri.parse("content://cloud.gitwide.ampverse.test.external/song");
        int saved=LibraryStore.read(context).size();
        Intent sender=new Intent().setComponent(new ComponentName(instrumentation.getContext().getPackageName(),ExternalAudioSenderActivity.class.getName())).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
        try{
            context.startActivity(sender);awaitPlaying();
            assertEquals(saved,LibraryStore.read(context).size());
            // Close the actual receiver Activity: only the playback-service grant should remain.
            instrumentation.runOnMainSync(()->{
                for(android.app.Activity a:androidx.test.runner.lifecycle.ActivityLifecycleMonitorRegistry.getInstance().getActivitiesInStage(androidx.test.runner.lifecycle.Stage.RESUMED))if(a instanceof MainActivity)a.finish();
            });
            Thread.sleep(300);
            assertEquals(PackageManager.PERMISSION_GRANTED,context.checkUriPermission(uri,android.os.Process.myPid(),android.os.Process.myUid(),Intent.FLAG_GRANT_READ_URI_PERMISSION));
            awaitPlaying();
            // An unreadable second open must not replace the playing file or change the library.
            awaitInvalidRequestRejection(sender);awaitPlaying();
            assertEquals(saved,LibraryStore.read(context).size());
        }finally{instrumentation.runOnMainSync(()->{Player p=PlaybackService.player();if(p!=null){p.pause();p.clearMediaItems();}});}
    }
    private void awaitInvalidRequestRejection(Intent sender)throws Exception{
        String requestId=java.util.UUID.randomUUID().toString();
        java.util.concurrent.CountDownLatch rejected=new java.util.concurrent.CountDownLatch(1);
        java.util.Map<android.view.View,android.view.ViewTreeObserver.OnGlobalLayoutListener> views=new java.util.HashMap<>();
        java.util.function.Consumer<android.app.Activity> observe=activity->{
            if(!(activity instanceof MainActivity))return;
            android.view.View root=activity.getWindow().getDecorView();
            if(views.containsKey(root))return;
            android.view.ViewTreeObserver.OnGlobalLayoutListener changed=()->{
                if(requestId.equals(activity.getIntent().getStringExtra("fixture_request_id"))&&hasOpenFailure(root))rejected.countDown();
            };
            views.put(root,changed);root.getViewTreeObserver().addOnGlobalLayoutListener(changed);
            changed.onGlobalLayout();
        };
        androidx.test.runner.lifecycle.ActivityLifecycleCallback lifecycle=(activity,stage)->{
            if(stage==androidx.test.runner.lifecycle.Stage.RESUMED)observe.accept(activity);
        };
        instrumentation.runOnMainSync(()->{
            androidx.test.runner.lifecycle.ActivityLifecycleMonitor monitor=androidx.test.runner.lifecycle.ActivityLifecycleMonitorRegistry.getInstance();
            monitor.addLifecycleCallback(lifecycle);
            for(android.app.Activity activity:monitor.getActivitiesInStage(androidx.test.runner.lifecycle.Stage.RESUMED))observe.accept(activity);
        });
        try{
            // A slow file manager must not let the old playing item satisfy this
            // request before Android has even created its receiving Activity.
            context.startActivity(new Intent(sender).putExtra("missing",true).putExtra("delay_ms",1500).putExtra("fixture_request_id",requestId));
            assertTrue("The invalid request must be visibly rejected before checking preserved playback or stopping its service",rejected.await(12,java.util.concurrent.TimeUnit.SECONDS));
            instrumentation.waitForIdleSync();
        }finally{
            instrumentation.runOnMainSync(()->{
                androidx.test.runner.lifecycle.ActivityLifecycleMonitorRegistry.getInstance().removeLifecycleCallback(lifecycle);
                for(java.util.Map.Entry<android.view.View,android.view.ViewTreeObserver.OnGlobalLayoutListener> entry:views.entrySet()){
                    android.view.ViewTreeObserver observer=entry.getKey().getViewTreeObserver();
                    if(observer.isAlive())observer.removeOnGlobalLayoutListener(entry.getValue());
                }
            });
        }
    }
    private static boolean hasOpenFailure(android.view.View view){
        if(view instanceof android.widget.TextView&&((android.widget.TextView)view).getText().toString().contains("Cannot open this audio file."))return true;
        if(view instanceof android.view.ViewGroup){
            android.view.ViewGroup group=(android.view.ViewGroup)view;
            for(int i=0;i<group.getChildCount();i++)if(hasOpenFailure(group.getChildAt(i)))return true;
        }
        return false;
    }
    private void awaitPlaying()throws Exception{
        long deadline=System.currentTimeMillis()+12000;boolean[] ready={false};
        do{instrumentation.runOnMainSync(()->{Player p=PlaybackService.player();ready[0]=p!=null&&p.isPlaying()&&p.getCurrentMediaItem()!=null&&"external-audio".equals(p.getCurrentMediaItem().mediaId);});if(ready[0])return;Thread.sleep(100);}while(System.currentTimeMillis()<deadline);
        String[] observed={"service unavailable"};
        instrumentation.runOnMainSync(()->{
            Player p=PlaybackService.player();
            OwnedAudioOutput output=PlaybackService.ownedOutput();
            observed[0]="owner="+PlaybackService.owner()+" player="+(p==null?"none":
                "state="+p.getPlaybackState()+" requested="+p.getPlayWhenReady()+
                " suppression="+p.getPlaybackSuppressionReason()+" item="+
                (p.getCurrentMediaItem()==null?"none":p.getCurrentMediaItem().mediaId)+
                " error="+p.getPlayerError())+
                " master="+(output==null?"none":"ready="+output.ready()+" frames="+output.presentedFrames()+
                " failure="+output.failure());
        });
        fail("Open-with did not produce active external-audio playback: "+observed[0]);
    }
}
