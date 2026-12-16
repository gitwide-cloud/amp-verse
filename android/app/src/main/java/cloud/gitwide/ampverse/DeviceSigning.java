package cloud.gitwide.ampverse;

/** Plain pairing rules shared with the desktop and server (amp-core device_auth). */
final class DeviceSigning {
    static final int MAX_NAME=64;
    private DeviceSigning(){}

    /** The text a device signs for one request. */
    static String message(String method,String pathAndQuery,String device,long time,String nonce){
        return "AMP-DEVICE-1\n"+method.toUpperCase(java.util.Locale.ROOT)+"\n"+pathAndQuery+"\n"+device+"\n"+time+"\n"+nonce;
    }

    static String controlTarget(String path, String session, byte[] body)
            throws java.security.GeneralSecurityException {
        byte[] hash = java.security.MessageDigest.getInstance("SHA-256").digest(body);
        return "AMP-CONTROL-1\n" + path + "\n" + session + "\n"
                + java.util.Base64.getEncoder().encodeToString(hash);
    }

    static boolean safe(String id){
        if(id==null||id.isEmpty()||id.length()>128)return false;
        for(int i=0;i<id.length();i++){char ch=id.charAt(i);if(!(ch<128&&(Character.isLetterOrDigit(ch)||ch=='-'||ch=='_')))return false;}
        return true;
    }

    /** Trims a device name and drops control characters. */
    static String clean(String name){
        if(name==null)return "";
        StringBuilder out=new StringBuilder();
        name.codePoints().filter(cp->!Character.isISOControl(cp)).forEach(out::appendCodePoint);
        String trimmed=out.toString().trim();
        return trimmed.codePointCount(0,trimmed.length())<=MAX_NAME?trimmed:trimmed.substring(0,trimmed.offsetByCodePoints(0,MAX_NAME));
    }
}
