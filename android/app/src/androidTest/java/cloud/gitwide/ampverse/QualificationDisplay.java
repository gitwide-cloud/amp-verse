package cloud.gitwide.ampverse;

import android.app.ActivityManager;
import android.app.ActivityOptions;
import android.content.Context;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.graphics.PixelFormat;
import android.hardware.display.DisplayManager;
import android.hardware.display.VirtualDisplay;
import android.media.Image;
import android.media.ImageReader;
import android.os.Bundle;
import android.os.Handler;
import android.os.HandlerThread;
import android.view.Display;
import androidx.test.platform.app.InstrumentationRegistry;

/** Keeps an isolated test Activity off the owner's physical screen. */
final class QualificationDisplay implements AutoCloseable {
    private final VirtualDisplay display;
    private final ImageReader buffers;
    private final HandlerThread consumer;

    private QualificationDisplay(VirtualDisplay display,ImageReader buffers,HandlerThread consumer){
        this.display=display;this.buffers=buffers;this.consumer=consumer;
    }

    static QualificationDisplay prepare(Context context,Intent activity){
        if(!"1".equals(InstrumentationRegistry.getArguments().getString("ampQaPrivateDisplay")))
            return new QualificationDisplay(null,null,null);
        if(android.os.Build.VERSION.SDK_INT<30||
                !context.getPackageName().equals("cloud.gitwide.ampverse.qualification")||
                !context.getPackageManager().hasSystemFeature(PackageManager.FEATURE_ACTIVITIES_ON_SECONDARY_DISPLAYS))
            throw new AssertionError("This device cannot run the isolated display test");
        var metrics=context.getResources().getDisplayMetrics();
        HandlerThread consumer=new HandlerThread("amp-qualification-display");
        ImageReader buffers=ImageReader.newInstance(metrics.widthPixels,metrics.heightPixels,PixelFormat.RGBA_8888,2);
        VirtualDisplay display=null;
        try{
            consumer.start();
            buffers.setOnImageAvailableListener(reader->{
                try(Image image=reader.acquireLatestImage()){}
                catch(IllegalStateException closing){/* Display is closing. */}
            },new Handler(consumer.getLooper()));
            display=context.getSystemService(DisplayManager.class).createVirtualDisplay(
                "AMP Verse test",metrics.widthPixels,metrics.heightPixels,metrics.densityDpi,
                buffers.getSurface(),DisplayManager.VIRTUAL_DISPLAY_FLAG_OWN_CONTENT_ONLY);
            if(display==null)throw new AssertionError("The private test display could not start");
            int id=display.getDisplay().getDisplayId();
            if(id==Display.DEFAULT_DISPLAY||
                    !context.getSystemService(ActivityManager.class).isActivityStartAllowedOnDisplay(context,id,activity))
                throw new AssertionError("The test Activity cannot launch on its private display");
            return new QualificationDisplay(display,buffers,consumer);
        }catch(RuntimeException|AssertionError failure){
            if(display!=null)display.release();
            buffers.close();if(consumer.isAlive())consumer.quitSafely();throw failure;
        }
    }

    Bundle options(){
        return display==null?null:ActivityOptions.makeBasic().setLaunchDisplayId(display.getDisplay().getDisplayId()).toBundle();
    }

    void verify(android.app.Activity activity){
        if(display==null)return;
        if(activity.getDisplay()==null||activity.getDisplay().getDisplayId()!=display.getDisplay().getDisplayId())
            throw new AssertionError("The test Activity did not use its private display");
        android.util.Log.i("AMP-LAN-QUALIFICATION","Cast UI running on private test display");
    }

    @Override public void close(){
        if(display!=null)display.release();
        if(buffers!=null)buffers.close();
        if(consumer!=null)consumer.quitSafely();
    }
}
