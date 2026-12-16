package cloud.gitwide.ampverse;

import androidx.media3.common.Timeline;
import androidx.media3.common.util.UnstableApi;
import androidx.media3.exoplayer.DefaultLoadControl;
import androidx.media3.exoplayer.LoadControl;
import androidx.media3.exoplayer.upstream.DefaultAllocator;

/** Start a direct live feed closer to its source without lowering buffers for ordinary playback. */
@UnstableApi
final class JoinLoadControl extends DefaultLoadControl {
    private static final long START_US = 250_000;
    private static final long REBUFFER_US = 450_000;
    private final Timeline.Period period = new Timeline.Period();
    private final Timeline.Window window = new Timeline.Window();

    JoinLoadControl() {
        super(new DefaultAllocator(true, androidx.media3.common.C.DEFAULT_BUFFER_SEGMENT_SIZE),
                1500, 6000, 1000, 1500, DEFAULT_TARGET_BUFFER_BYTES, true,
                DEFAULT_BACK_BUFFER_DURATION_MS, DEFAULT_RETAIN_BACK_BUFFER_FROM_KEYFRAME);
    }

    @Override
    public boolean shouldStartPlayback(LoadControl.Parameters parameters) {
        int index = parameters.timeline.getIndexOfPeriod(parameters.mediaPeriodId.periodUid);
        if (index != androidx.media3.common.C.INDEX_UNSET) {
            int windowIndex = parameters.timeline.getPeriod(index, period).windowIndex;
            String mediaId = parameters.timeline.getWindow(windowIndex, window).mediaItem.mediaId;
            if (mediaId.startsWith("amp-join-")) {
                return directFeedReady(parameters.bufferedDurationUs, parameters.rebuffering, parameters.playbackSpeed);
            }
        }
        return super.shouldStartPlayback(parameters);
    }

    static boolean directFeedReady(long bufferedUs, boolean rebuffering, float speed) {
        long minimumUs = rebuffering ? REBUFFER_US : START_US;
        return bufferedUs >= minimumUs * speed;
    }
}
