package cloud.gitwide.ampverse;

import android.content.Context;
import android.graphics.Canvas;
import android.graphics.Color;
import android.graphics.Paint;
import android.os.SystemClock;
import android.view.View;

@androidx.annotation.OptIn(markerClass = androidx.media3.common.util.UnstableApi.class)
final class SpectrumView extends View {
    private final Paint paint=new Paint();
    private final float[] levels=new float[24];
    private final boolean header;
    private boolean observing;
    private static int observers;
    SpectrumView(Context context){this(context,false);}
    SpectrumView(Context context,boolean header){super(context);this.header=header;setContentDescription(header?"Live deck audio spectrum · A amber, B cyan":"Live audio spectrum");setBackgroundColor(header?Color.TRANSPARENT:Color.rgb(4,6,8));}
    private void observe(boolean value){if(value==observing)return;observing=value;observers+=value?1:-1;AudioDsp.visible=observers>0;}
    @Override protected void onAttachedToWindow(){super.onAttachedToWindow();observe(getWindowVisibility()==VISIBLE);invalidate();}
    @Override protected void onWindowVisibilityChanged(int visibility){super.onWindowVisibilityChanged(visibility);observe(isAttachedToWindow()&&visibility==VISIBLE);if(visibility==VISIBLE)invalidate();}
    @Override protected void onDetachedFromWindow(){observe(false);super.onDetachedFromWindow();}
    @Override protected void onDraw(Canvas canvas){
        super.onDraw(canvas);float[] current=AudioDsp.spectrum;boolean fresh=SystemClock.elapsedRealtime()-AudioDsp.spectrumTime<250;float width=getWidth()/24f,height=getHeight()/12f;
        for(int band=0;band<24;band++){
            float target=fresh?current[band]:0;int color=0xffffd400;
            if(header){boolean dj="dj".equals(PlaybackService.owner());OwnedPcmMixer.Source source=dj?(band<12?OwnedPcmMixer.Source.DECK_A:OwnedPcmMixer.Source.DECK_B):OwnedPcmMixer.Source.PLAYER;AudioDsp.Spectrum frame=AudioDsp.spectrum(source);target=frame!=null&&SystemClock.elapsedRealtime()-frame.time<250?frame.levels[dj?(band%12)*2:band]:0;color=dj&&band>=12?DjEngine.CYAN:DjEngine.AMBER;DjEngine engine=PlaybackService.existingDj();if(dj&&(engine==null||!engine.decks[band<12?0:1].isPlaying()))target=0;}
            levels[band]=Math.max(target,levels[band]-.055f);
            for(int cell=0;cell<12;cell++){paint.setColor(cell<levels[band]*12?(header?color:Color.rgb(cell<6?85:220,cell<10?235:190,15)):(header?Color.TRANSPARENT:Color.rgb(20,24,26)));canvas.drawRect(band*width+(header?.3f:2),getHeight()-(cell+1)*height+1,(band+1)*width-(header?.3f:2),getHeight()-cell*height-1,paint);}
        }
        if(getWindowVisibility()==VISIBLE)postInvalidateDelayed(33);
    }
}
