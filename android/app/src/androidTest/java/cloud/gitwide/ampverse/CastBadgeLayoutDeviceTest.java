package cloud.gitwide.ampverse;

import android.content.Context;
import androidx.test.core.app.ActivityScenario;
import org.json.JSONObject;
import java.lang.reflect.Field;
import java.util.concurrent.atomic.AtomicInteger;
import android.view.View;
import android.view.ViewGroup;
import android.widget.LinearLayout;
import androidx.test.platform.app.InstrumentationRegistry;
import org.junit.Test;
import static org.junit.Assert.*;

public class CastBadgeLayoutDeviceTest {
    private static Object field(Object target,String name)throws Exception{Field f=CastPanel.class.getDeclaredField(name);f.setAccessible(true);return f.get(target);}
    private static void field(Object target,String name,Object value)throws Exception{Field f=CastPanel.class.getDeclaredField(name);f.setAccessible(true);f.set(target,value);}
    @Test public void controlSourceOpensBoundControlsBesideHeroWithoutPlayback(){
        AtomicInteger playback=new AtomicInteger();
        try(ActivityScenario<MainActivity> scenario=ActivityScenario.launch(MainActivity.class)){
            scenario.onActivity(activity->{
                CastPanel panel=new CastPanel(activity,new Appearance(activity),new CastPanel.Listener(){public void listen(String url,String name){playback.incrementAndGet();}public void stopListening(){playback.incrementAndGet();}});
                try(java.net.ServerSocket host=new java.net.ServerSocket(0)){
                    host.setSoTimeout(200);
                    JSONObject snapshot=new JSONObject().put("server_id","host").put("station_id","station").put("casting",new JSONObject().put("version",1).put("owner_server_id","host").put("owner_station_id","station").put("control_target","station").put("source_label","R&B Smart Radio"));
                    field(panel,"client",new CastClient("http://127.0.0.1:"+host.getLocalPort(),""));field(panel,"verified",true);field(panel,"casting",CastIdentity.read(snapshot));panel.refreshAvailability();
                    activity.setContentView(panel);View controls=(View)field(panel,"sourceControlsCard");assertEquals(View.GONE,controls.getVisibility());
                    ((View)field(panel,"controlSource")).performClick();
                    int width=Math.round(360*activity.getResources().getDisplayMetrics().density);panel.measure(View.MeasureSpec.makeMeasureSpec(width,View.MeasureSpec.EXACTLY),View.MeasureSpec.makeMeasureSpec(0,View.MeasureSpec.UNSPECIFIED));panel.layout(0,0,width,panel.getMeasuredHeight());
                    assertTrue("Source controls remain hidden behind library",controls.isShown());
                    assertSame("Source controls must share the hero card",((View)field(panel,"controlSource")).getParent(),controls.getParent());
                    assertEquals(0,playback.get());
                    try(java.net.Socket unexpected=host.accept()){fail("Opening source controls issued a network playback request");}catch(java.net.SocketTimeoutException expected){}
                    assertEquals(View.GONE,((View)field(panel,"connectionFields")).getVisibility());
                }catch(Exception error){throw new AssertionError(error);}finally{panel.close();}
            });
        }
    }

    @Test public void actualBadgeWrapsItsLabelInsideWideStationColumn(){
        InstrumentationRegistry.getInstrumentation().runOnMainSync(()->{
            Context context=InstrumentationRegistry.getInstrumentation().getTargetContext();
            LinearLayout station=new LinearLayout(context);station.setOrientation(LinearLayout.VERTICAL);
            CastBadgeView badge=new CastBadgeView(context);station.addView(badge);badge.setText("Google · DLNA");badge.setVisibility(View.VISIBLE);
            assertEquals(ViewGroup.LayoutParams.WRAP_CONTENT,badge.getLayoutParams().width);
            assertEquals(ViewGroup.LayoutParams.WRAP_CONTENT,badge.getLayoutParams().height);
            int width=Math.round(360*context.getResources().getDisplayMetrics().density);
            station.measure(View.MeasureSpec.makeMeasureSpec(width,View.MeasureSpec.EXACTLY),View.MeasureSpec.makeMeasureSpec(0,View.MeasureSpec.UNSPECIFIED));
            station.layout(0,0,width,station.getMeasuredHeight());
            assertTrue("Casting marker became a full-width banner",badge.getMeasuredWidth()<width*0.75);
            assertNotNull("Casting marker needs its green dot",badge.getCompoundDrawables()[0]);
        });
    }
}
