package cloud.gitwide.ampverse;

import android.app.Activity;
import android.app.AlertDialog;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.TextView;
import android.widget.Toast;
import java.text.DateFormat;
import java.util.Date;
import java.util.LinkedHashMap;
import java.util.Map;
import org.json.JSONArray;
import org.json.JSONObject;

/** A preview of the exact versions an explicit review decision will affect. */
final class PlaylistConflictReviewUi {
    private PlaylistConflictReviewUi() {}

    static void show(Activity activity,JSONObject list)throws Exception {
        JSONObject state=PlaylistSync.stateFor(activity,list);
        String id=list.getJSONObject("_sync_envelope").getString("document_id");
        JSONObject reviewed=state.getJSONObject("documents").getJSONObject(id);
        if(!PlaylistSyncModel.canReview(reviewed)){
            new AlertDialog.Builder(activity).setTitle("Playlist review")
                .setMessage("Both versions must be available. Connect and open the review again.")
                .setPositiveButton("Close",null).show();
            return;
        }
        JSONObject current=reviewed.getJSONObject("current"), desired=reviewed.getJSONObject("desired");
        JSONObject baseline=reviewed.optJSONObject("desired_base_document");
        if(baseline==null)baseline=new JSONObject();
        String theirs=otherVersionLabel(state,current);
        long received=reviewed.optLong("current_received_ms");
        if(received>0)theirs+="\nReceived "+DateFormat.getDateTimeInstance(DateFormat.SHORT,DateFormat.SHORT).format(new Date(received));

        LinearLayout comparison=new LinearLayout(activity);
        boolean wide=activity.getResources().getConfiguration().screenWidthDp>=640;
        comparison.setOrientation(wide?LinearLayout.HORIZONTAL:LinearLayout.VERTICAL);
        comparison.addView(version(activity,"Your version",baseline,desired.getJSONObject("document")),column(wide));
        comparison.addView(version(activity,theirs,baseline,current.getJSONObject("document")),column(wide));
        LinearLayout content=new LinearLayout(activity);
        content.setOrientation(LinearLayout.VERTICAL);
        int inset=(int)(16*activity.getResources().getDisplayMetrics().density);
        content.setPadding(inset,inset,inset,inset);
        content.addView(comparison);
        JSONObject earlier=reviewed.optJSONObject("other_local_draft");
        if(earlier!=null){
            content.addView(version(activity,"Your earlier edit",baseline,earlier.getJSONObject("document")));
        }
        TextView help=new TextView(activity);
        help.setText("Keep both saves your changes as a separate playlist.");
        content.addView(help);
        ScrollView scroll=new ScrollView(activity);
        scroll.addView(content);
        AlertDialog dialog=new AlertDialog.Builder(activity)
            .setTitle("Review playlist changes").setView(scroll)
            .setPositiveButton("Keep mine",null)
            .setNeutralButton("Keep both",null)
            .setNegativeButton("Use theirs",null)
            .create();
        dialog.setOnShowListener(ignored->{
            decision(activity,dialog,AlertDialog.BUTTON_POSITIVE,list,reviewed,"mine");
            decision(activity,dialog,AlertDialog.BUTTON_NEUTRAL,list,reviewed,"both");
            decision(activity,dialog,AlertDialog.BUTTON_NEGATIVE,list,reviewed,"theirs");
        });
        dialog.show();
    }

    private static LinearLayout.LayoutParams column(boolean wide){
        return wide?new LinearLayout.LayoutParams(0,-2,1):new LinearLayout.LayoutParams(-1,-2);
    }
    private static String otherVersionLabel(JSONObject state,JSONObject current){
        JSONObject revision=current.optJSONObject("revision");
        String writer=revision==null?"":revision.optString("device_id");
        if(!writer.isEmpty()&&writer.equals(state.optString("device_id")))return "Other saved version";
        JSONArray devices=state.optJSONArray("paired_devices");
        if(!writer.isEmpty()&&devices!=null){
            for(int i=0;i<devices.length();i++){
                JSONObject device=devices.optJSONObject(i);
                if(device!=null&&writer.equals(device.optString("id"))&&!device.optString("name").trim().isEmpty())
                    return device.optString("name")+"’s version";
            }
        }
        String owner=current.isNull("owner_name")?"":current.optString("owner_name").trim();
        return owner.isEmpty()?"Other version":owner+"’s version";
    }
    private static TextView version(Activity activity,String label,JSONObject baseline,JSONObject version)throws Exception {
        TextView text=new TextView(activity);
        text.setText(label+"\n"+summary(baseline,version)+"\n");
        return text;
    }
    static String summary(JSONObject baseline,JSONObject version)throws Exception {
        StringBuilder text=new StringBuilder(version.optString("name","Playlist"));
        JSONArray songs=version.optJSONArray("tracks"),previous=baseline.optJSONArray("tracks");
        if(songs!=null){
            text.append("\n").append(songs.length()).append(songs.length()==1?" song":" songs");
            Map<String,Integer> delta=new LinkedHashMap<>();
            songCounts(delta,previous,-1);
            songCounts(delta,songs,1);
            int changes=0;
            for(Map.Entry<String,Integer> song:delta.entrySet()){
                int count=song.getValue();
                if(count==0)continue;
                if(changes<8)text.append("\n").append(count>0?"Added ":"Removed ")
                    .append(PlaylistContentsData.title("",song.getKey()))
                    .append(Math.abs(count)>1?" ×"+Math.abs(count):"");
                changes++;
            }
            if(changes>8)text.append("\n").append(changes-8).append(" more song changes");
            if(changes==0&&!PlaylistSyncModel.equal(songs,previous))text.append("\nSong order changed");
        }else{
            for(String[] field:new String[][]{{"filters","Filters"},{"folders","Folders"},
                    {"playlist_sources","Playlist sources"},{"excluded","Excluded songs"},
                    {"allowed","Selected songs"},{"style","Mixing style"},{"target_energy","Target energy"}}){
                if(!PlaylistSyncModel.equal(baseline.opt(field[0]),version.opt(field[0])))
                    text.append("\n").append(field[1]).append(" changed");
            }
        }
        return text.toString();
    }
    private static void songCounts(Map<String,Integer> counts,JSONArray songs,int direction){
        if(songs==null)return;
        for(int i=0;i<songs.length();i++){
            JSONObject song=songs.optJSONObject(i);
            if(song!=null)counts.merge(song.optString("relative_path"),direction,Integer::sum);
        }
    }
    private static void decision(Activity activity,AlertDialog dialog,int button,JSONObject list,JSONObject reviewed,String choice){
        dialog.getButton(button).setOnClickListener(view->{
            try{
                PlaylistSync.review(activity,list,choice,reviewed);
                dialog.dismiss();
            }catch(Exception error){
                Toast.makeText(activity,PlainError.message(error),Toast.LENGTH_LONG).show();
            }
        });
    }
}
