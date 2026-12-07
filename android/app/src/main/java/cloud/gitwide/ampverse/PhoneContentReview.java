package cloud.gitwide.ampverse;

import android.app.Activity;
import android.app.AlertDialog;
import android.content.Context;
import android.os.Handler;
import android.os.Looper;
import android.widget.*;
import androidx.media3.common.MediaItem;
import java.util.*;

/** Explicit bulk marking through the same guarded owner API used by a single song. */
final class PhoneContentReview {
  private Activity activity;
  private List<MediaItem> songs;
  private Runnable refresh;
  private AlertDialog dialog;
  private ContentReviewBatch job;
  private final Handler main=new Handler(Looper.getMainLooper());
  PhoneContentReview(Activity activity,List<MediaItem> songs,Runnable refresh) {
    this.activity=activity;this.songs=Collections.unmodifiableList(new ArrayList<>(songs));this.refresh=refresh;
  }
  boolean busy(){return job!=null;}
  void show() {
    if(!alive()||songs.isEmpty())return;
    dialog=new AlertDialog.Builder(activity).setTitle("Mark content · "+songs.size()+" matching songs")
        .setItems(new String[]{"Choose songs…","All "+songs.size()+" matching songs"},(d,which)->{
          if(which==0)chooseSongs();else chooseLabel(songs);
        }).setNegativeButton("Cancel",(d,n)->close()).setOnCancelListener(d->close()).create();
    dialog.show();
  }
  private boolean alive(){return activity!=null&&!activity.isFinishing()&&!activity.isDestroyed();}
  private void chooseSongs() {
    if(!alive())return;
    List<MediaItem> snapshot=songs;boolean[] checked=new boolean[snapshot.size()];
    String[] names=new String[snapshot.size()];
    for(int i=0;i<names.length;i++){
      MediaItem item=snapshot.get(i);String title=String.valueOf(item.mediaMetadata.title);
      String artist=item.mediaMetadata.artist==null?"":item.mediaMetadata.artist.toString();
      names[i]=artist.isEmpty()?title:title+" · "+artist;
    }
    AlertDialog selection=new AlertDialog.Builder(activity).setTitle("Choose songs to mark")
        .setMultiChoiceItems(names,checked,(d,which,value)->{
          boolean any=false;for(boolean selected:checked)any|=selected;
          ((AlertDialog)d).getButton(AlertDialog.BUTTON_POSITIVE).setEnabled(any);
        }).setPositiveButton("Next",(d,n)->{
          List<MediaItem> selected=new ArrayList<>();
          for(int i=0;i<checked.length;i++)if(checked[i])selected.add(snapshot.get(i));
          if(!selected.isEmpty())chooseLabel(selected);
        }).setNegativeButton("Cancel",(d,n)->close()).setOnCancelListener(d->close()).create();
    dialog=selection;selection.show();selection.getButton(AlertDialog.BUTTON_POSITIVE).setEnabled(false);
  }
  private void chooseLabel(List<MediaItem> selected) {
    if(!alive())return;
    List<MediaItem> snapshot=Collections.unmodifiableList(new ArrayList<>(selected));
    String[] labels={"Clean","Explicit","Unknown"};
    dialog=new AlertDialog.Builder(activity).setTitle("Mark "+snapshot.size()+" songs")
        .setItems(labels,(d,which)->confirm(snapshot,labels[which]))
        .setNegativeButton("Cancel",(d,n)->close()).setOnCancelListener(d->close()).create();
    dialog.show();
  }
  private void confirm(List<MediaItem> selected,String label) {
    if(!alive())return;
    dialog=new AlertDialog.Builder(activity).setTitle("Mark "+selected.size()+" songs "+label+"?")
        .setMessage("Saves AMP content markings in each song’s owning Library. Music files, cues and playlists stay in place.\n\nSongs without verified preparation, unavailable owners or newer markings are reported individually.")
        .setPositiveButton("Mark songs",(d,n)->start(selected,label))
        .setNegativeButton("Cancel",(d,n)->close()).setOnCancelListener(d->close()).create();
    dialog.show();
  }
  private void start(List<MediaItem> selected,String label) {
    if(!alive())return;
    Context owner=activity.getApplicationContext();
    List<MediaItem> snapshot=Collections.unmodifiableList(new ArrayList<>(selected));
    LinearLayout page=new LinearLayout(activity);page.setOrientation(LinearLayout.VERTICAL);
    int padding=Math.round(20*activity.getResources().getDisplayMetrics().density);page.setPadding(padding,padding,padding,padding);
    TextView status=new TextView(activity);status.setText("Preparing "+snapshot.size()+" content markings…");page.addView(status);
    ProgressBar bar=new ProgressBar(activity,null,android.R.attr.progressBarStyleHorizontal);bar.setMax(snapshot.size());page.addView(bar);
    AlertDialog progress=new AlertDialog.Builder(activity).setTitle("Marking songs "+label)
        .setView(page).setCancelable(false).setNegativeButton("Stop after current song",null).create();
    job=new ContentReviewBatch(snapshot.size(),index->{
      ContentReviewProtocol.SavedReview saved=ContentReviewProtocol.capture(owner,snapshot.get(index)).save(label);
      main.post(()->{DjEngine dj=PlaybackService.existingDj();if(dj!=null)dj.applyContent(saved);});
    },update->main.post(()->{
      if(!alive())return;
      bar.setProgress(update.processed);
      status.setText(update.processed+" / "+update.total+" checked · "+update.saved+" saved · "+update.failed+" not marked");
      if(update.finished)finish(update,snapshot);
    }));
    dialog=progress;
    progress.setOnShowListener(d->progress.getButton(AlertDialog.BUTTON_NEGATIVE).setOnClickListener(v->{
      if(job!=null)job.cancel();status.setText("Stopping after the current song is confirmed…");v.setEnabled(false);
    }));
    try {job.start();progress.show();}
    catch(java.util.concurrent.RejectedExecutionException busy){
      Activity current=activity;close();Toast.makeText(current,"Another content marking is still saving. Try again when it finishes.",Toast.LENGTH_LONG).show();
    }
  }
  private void finish(ContentReviewBatch.Progress result,List<MediaItem> selected) {
    if(!alive()){close();return;}
    Activity current=activity;Runnable reload=refresh;AlertDialog previous=dialog;dialog=null;
    if(previous!=null)previous.dismiss();job=null;
    if(reload!=null)reload.run();
    String report=result.saved+" content markings saved. "+result.failed+" could not be marked.";
    if(result.cancelled)report+=" Stopped with "+(result.total-result.processed)+" songs untouched.";
    if(result.firstError!=null)report+="\n\nFirst problem: "+result.firstError;
    AlertDialog.Builder summary=new AlertDialog.Builder(current).setTitle("Content review complete").setMessage(report)
        .setPositiveButton("Close",(d,n)->close()).setOnCancelListener(d->close());
    if(!result.failures.isEmpty())summary.setNeutralButton("Failed songs ("+result.failed+")",(d,n)->{
      if(!alive())return;
      String[] problems=new String[result.failures.size()];
      for(int i=0;i<problems.length;i++){
        ContentReviewBatch.Failure failure=result.failures.get(i);MediaItem song=selected.get(failure.index);
        String artist=song.mediaMetadata.artist==null?"":song.mediaMetadata.artist+" · ";
        problems[i]=artist+song.mediaMetadata.title+"\n"+song.mediaId+"\n"+failure.reason;
      }
      dialog=new AlertDialog.Builder(current).setTitle("Songs not marked").setItems(problems,null)
          .setPositiveButton("Close",(ignored,which)->close()).setOnCancelListener(ignored->close()).create();dialog.show();
    });
    dialog=summary.create();dialog.show();
  }
  void close() {
    if(job!=null)job.cancel();job=null;
    AlertDialog previous=dialog;dialog=null;if(previous!=null)previous.dismiss();
    activity=null;songs=Collections.emptyList();refresh=null;
  }
}
