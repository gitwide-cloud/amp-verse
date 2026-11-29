package cloud.gitwide.ampverse;
import android.app.*;
import android.os.*;
import androidx.media3.common.*;
import androidx.media3.exoplayer.ExoPlayer;
import java.util.List;

/** A bounded sample does not replace the Player queue or load the DJ decks. */
@androidx.annotation.OptIn(markerClass=androidx.media3.common.util.UnstableApi.class)
final class PlaylistPreview {
    static void show(Activity activity,List<MediaItem> items,Runnable player,Runnable dj){
        if(items.isEmpty()||activity.isFinishing())return;
        ExoPlayer sample=new ExoPlayer.Builder(activity.getApplicationContext()).setMediaSourceFactory(new StationMediaSourceFactory(activity.getApplicationContext())).build();
        Handler main=new Handler(Looper.getMainLooper());
        AlertDialog dialog=new AlertDialog.Builder(activity).setTitle("Playlist preview").setMessage("Sample · "+items.get(0).mediaMetadata.title+"\nUses Android’s current audio route. Existing Player/DJ audio keeps playing; this sample is not broadcast.")
            .setPositiveButton("Send to Player",(d,w)->{sample.pause();sample.clearMediaItems();player.run();}).setNeutralButton("Send to DJ",(d,w)->{sample.pause();sample.clearMediaItems();dj.run();}).setNegativeButton("Close",null).create();
        Runnable stop=()->{sample.pause();if(dialog.isShowing())dialog.setMessage("Sample finished. Choose where to play the playlist.");};
        Application.ActivityLifecycleCallbacks lifecycle=new Application.ActivityLifecycleCallbacks(){
            public void onActivityCreated(Activity a,Bundle b){}public void onActivityStarted(Activity a){}public void onActivityResumed(Activity a){}
            public void onActivityPaused(Activity a){if(a==activity&&dialog.isShowing())dialog.dismiss();}public void onActivityStopped(Activity a){}
            public void onActivitySaveInstanceState(Activity a,Bundle b){}public void onActivityDestroyed(Activity a){if(a==activity&&dialog.isShowing())dialog.dismiss();}
        };
        dialog.setOnDismissListener(d->{main.removeCallbacks(stop);sample.release();activity.getApplication().unregisterActivityLifecycleCallbacks(lifecycle);});
        dialog.setOnShowListener(d->{for(int id:new int[]{-1,-2,-3}){dialog.getButton(id).setAllCaps(false);dialog.getButton(id).setMinHeight((int)(48*activity.getResources().getDisplayMetrics().density));}sample.setAudioAttributes(new AudioAttributes.Builder().setUsage(C.USAGE_MEDIA).setContentType(C.AUDIO_CONTENT_TYPE_MUSIC).build(),false);sample.setMediaItem(items.get(0));sample.prepare();sample.play();main.postDelayed(stop,20000);});
        sample.addListener(new Player.Listener(){@Override public void onPlayerError(PlaybackException error){sample.pause();if(dialog.isShowing())dialog.setMessage("Could not play this sample. Check the server connection or download the playlist for offline use.");}});
        activity.getApplication().registerActivityLifecycleCallbacks(lifecycle);dialog.show();
    }
}
