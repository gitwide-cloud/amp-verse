package cloud.gitwide.ampverse;

import android.content.Context;
import android.os.Handler;
import androidx.media3.common.*;
import androidx.media3.exoplayer.*;
import androidx.media3.exoplayer.audio.*;
import androidx.media3.exoplayer.mediacodec.*;
import androidx.media3.exoplayer.source.MediaSource;
import androidx.media3.extractor.metadata.id3.BinaryFrame;
import java.nio.ByteBuffer;
import java.nio.charset.StandardCharsets;
import org.json.JSONObject;

/** Keeps the input period's gain on Media3's timestamped output-format queue. */
@androidx.annotation.OptIn(markerClass=androidx.media3.common.util.UnstableApi.class)
final class StreamAudioRenderer extends MediaCodecAudioRenderer {
  private static final String FRAME = "AMPVerseSessionGain";
  private final OwnedMediaAudioSink owned;
  private final Context context;
  private MediaSource.MediaPeriodId inputPeriod;
  private StreamLoudness inputGain;
  private Format outputFormat;

  StreamAudioRenderer(Context context, MediaCodecAdapter.Factory factory, MediaCodecSelector selector,
      boolean decoderFallback, Handler handler, AudioRendererEventListener listener, OwnedMediaAudioSink sink) {
    super(context, factory, selector, decoderFallback, handler, listener, sink);
    owned = sink;
    this.context=context;
  }

  @Override protected DecoderReuseEvaluation onInputFormatChanged(FormatHolder holder)
      throws ExoPlaybackException {
    MediaSource.MediaPeriodId period = getMediaPeriodId();
    if (inputGain == null || period == null || !period.equals(inputPeriod)) {
      inputPeriod = period;
      String token = java.util.UUID.randomUUID().toString();
      Timeline timeline = getTimeline();
      if (period != null && !period.isAd() && timeline.getIndexOfPeriod(period.periodUid) >= 0) {
        Timeline.Period current = timeline.getPeriodByUid(period.periodUid, new Timeline.Period());
        MediaItem item = timeline.getWindow(current.windowIndex, new Timeline.Window()).mediaItem;
        StreamLoudness measured = StreamLoudness.from(item, PlaybackLoudness.forItem(context,item));
        inputGain = new StreamLoudness(token, measured.mediaId, measured.gainDb);
      } else inputGain = new StreamLoudness(token, null);
    }
    if (holder.format != null) holder.format = stamp(holder.format, inputGain);
    return super.onInputFormatChanged(holder);
  }

  @Override protected boolean processOutputBuffer(long positionUs, long elapsedRealtimeUs,
      MediaCodecAdapter codec, ByteBuffer buffer, int index, int flags, int sampleCount,
      long presentationUs, boolean decodeOnly, boolean last, Format format) throws ExoPlaybackException {
    if (outputFormat != format) {
      owned.bindStream(snapshot(format));
      outputFormat = format;
    }
    return super.processOutputBuffer(positionUs, elapsedRealtimeUs, codec, buffer, index, flags,
        sampleCount, presentationUs, decodeOnly, last, format);
  }

  static Format stamp(Format format, StreamLoudness gain) {
    try {
      JSONObject payload = new JSONObject().put("source", gain.source).put("media_id",gain.mediaId)
          .put("gain_db", gain.gainDb == null ? JSONObject.NULL : gain.gainDb);
      BinaryFrame frame = new BinaryFrame(FRAME, payload.toString().getBytes(StandardCharsets.UTF_8));
      Metadata metadata = format.metadata == null ? new Metadata(frame)
          : format.metadata.copyWithAppendedEntries(frame);
      return format.buildUpon().setMetadata(metadata).build();
    } catch (org.json.JSONException invalid) { throw new IllegalStateException(invalid); }
  }

  static StreamLoudness snapshot(Format format) {
    StreamLoudness snapshot = null;
    if (format.metadata != null) for (int i = 0; i < format.metadata.length(); i++) {
      Metadata.Entry entry = format.metadata.get(i);
      if (entry instanceof BinaryFrame && FRAME.equals(((BinaryFrame)entry).id)) {
        try {
          JSONObject data = new JSONObject(new String(((BinaryFrame)entry).data, StandardCharsets.UTF_8));
          snapshot = new StreamLoudness(data.getString("source"),data.getString("media_id"), data.isNull("gain_db") ? null : data.getDouble("gain_db"));
        } catch (Exception invalid) { throw new IllegalStateException("Invalid session loudness snapshot", invalid); }
      }
    }
    if (snapshot == null) throw new IllegalStateException("Decoded stream has no loudness identity");
    return snapshot;
  }

  @Override protected void onPositionReset(long positionUs, boolean joining) throws ExoPlaybackException {
    super.onPositionReset(positionUs, joining);
    outputFormat = null;
  }

  @Override protected void onDisabled() {
    try { super.onDisabled(); }
    finally { inputPeriod = null; inputGain = null; outputFormat = null; }
  }
}
