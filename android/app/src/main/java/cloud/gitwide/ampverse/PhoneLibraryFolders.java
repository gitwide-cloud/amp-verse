package cloud.gitwide.ampverse;
import android.content.Context;
import android.net.Uri;
import android.provider.DocumentsContract;
import androidx.media3.common.MediaItem;
import java.util.*;

/** Browse saved song references; never crawl the device or request broader storage access. */
final class PhoneLibraryFolders {
    static String parent(String path){int slash=path.lastIndexOf('/');return slash<0?"":path.substring(0,slash);}
    static boolean inside(String path,String folder){return folder.isEmpty()||path.equals(folder)||path.startsWith(folder+"/");}
    static List<String> children(Collection<String> paths,String folder){SortedSet<String> children=new TreeSet<>(String.CASE_INSENSITIVE_ORDER);String prefix=folder.isEmpty()?"":folder+"/";for(String path:paths){if(!inside(path,folder)||path.equals(folder))continue;String rest=path.substring(prefix.length());int slash=rest.indexOf('/');children.add(prefix+(slash<0?rest:rest.substring(0,slash)));}return new ArrayList<>(children);}
    static String label(String folder){int slash=folder.lastIndexOf('/');String name=folder.substring(slash+1);int colon=name.indexOf(':');return colon>=0?name.substring(colon+1):name;}
    static String of(Context context,MediaItem item){
        Uri uri=item.localConfiguration==null?null:item.localConfiguration.uri;
        if(uri!=null&&DocumentsContract.isDocumentUri(context,uri)){String id=DocumentsContract.getDocumentId(uri);if(id.contains("/"))return parent(id);}
        String saved=context.getSharedPreferences("phone-folders",0).getString(item.mediaId,"");if(!saved.isEmpty())return saved;
        if(uri!=null&&"file".equals(uri.getScheme())&&uri.getPath()!=null)return uri.getPath().startsWith(context.getFilesDir().getPath()+"/")?"Imported music":parent(uri.getPath()).replaceFirst("^/+","");
        return "Other music";
    }
}
