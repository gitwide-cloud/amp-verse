package cloud.gitwide.ampverse;

import java.io.*;
import java.security.MessageDigest;

/** Reuse only a complete, unchanged download inside the app's update folder. */
final class CachedApk {
    static boolean verified(File directory,File file,long size,String hash)throws Exception {
        if(!file.getCanonicalPath().startsWith(directory.getCanonicalPath()+File.separator)
            ||!hash.matches("[a-fA-F0-9]{64}")||size<1||!file.isFile()||file.length()!=size)return false;
        MessageDigest digest=MessageDigest.getInstance("SHA-256");
        try(InputStream input=new FileInputStream(file)){
            byte[] bytes=new byte[65536];int count;
            while((count=input.read(bytes))!=-1)digest.update(bytes,0,count);
        }
        StringBuilder hex=new StringBuilder();for(byte value:digest.digest())hex.append(String.format(java.util.Locale.ROOT,"%02x",value));
        return hex.toString().equalsIgnoreCase(hash);
    }
}
