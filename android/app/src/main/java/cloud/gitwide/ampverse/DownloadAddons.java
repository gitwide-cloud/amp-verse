package cloud.gitwide.ampverse;

import android.app.*;
import android.content.*;
import android.content.pm.*;
import java.util.*;

/** Discover explicitly installed client-side Lab add-ons; never contacts a server. */
public final class DownloadAddons {
 public static final String ACTION="cloud.gitwide.ampverse.LAB_ADDON";
 private DownloadAddons(){}
 public static void open(Activity activity){
  ArrayList<ResolveInfo> plugins=new ArrayList<>();
  for(ResolveInfo found:activity.getPackageManager().queryIntentActivities(new Intent(ACTION).addCategory(Intent.CATEGORY_DEFAULT),PackageManager.GET_META_DATA)){
   ActivityInfo entry=found.activityInfo;if(entry!=null&&entry.exported&&entry.metaData!=null&&entry.metaData.getInt("amp.lab.addon")==1)plugins.add(found);
  }
  plugins.sort((a,b)->a.loadLabel(activity.getPackageManager()).toString().compareToIgnoreCase(b.loadLabel(activity.getPackageManager()).toString()));
  if(plugins.isEmpty()){new AlertDialog.Builder(activity).setTitle("Lab add-ons").setMessage("No compatible Lab add-ons are installed. Install an Android add-on package, then open this list again.").setPositiveButton("OK",null).show();return;}
  String[] names=new String[plugins.size()];for(int i=0;i<names.length;i++)names[i]=plugins.get(i).loadLabel(activity.getPackageManager()).toString();
  new AlertDialog.Builder(activity).setTitle("Lab add-ons").setItems(names,(dialog,index)->{ActivityInfo entry=plugins.get(index).activityInfo;Intent launch=new Intent(ACTION).setComponent(new ComponentName(entry.packageName,entry.name));try{activity.startActivity(launch);}catch(ActivityNotFoundException|SecurityException error){new AlertDialog.Builder(activity).setMessage("This add-on is no longer available. Reopen the add-on list.").setPositiveButton("OK",null).show();}}).setNegativeButton("Close",null).show();
 }
}
