package cloud.gitwide.ampverse;

import android.content.Context;
import android.content.SharedPreferences;
import android.os.Build;
import android.security.keystore.KeyGenParameterSpec;
import android.security.keystore.KeyProperties;
import android.util.Base64;
import java.io.*;
import java.net.*;
import java.nio.charset.StandardCharsets;
import java.security.*;
import java.util.*;
import org.json.JSONObject;

/**
 * This phone's identity for pairing. The key pair lives in the Android
 * Keystore: the private half never leaves the phone. The server pairs the
 * phone automatically, after which syncing its own playlists and sending
 * music need no server password. Requests are signed over the same text the
 * desktop signs (see {@link DeviceSigning#message}).
 */
final class DeviceKey {
    private static final String ALIAS="amp-device-key",PREFS="device-identity";
    private static volatile Context app;
    private static final Map<String,Long> tried=new HashMap<>();
    private static final Set<String> paired=new HashSet<>();
    private static long nameGeneration;
    private DeviceKey(){}

    static void init(Context c){if(app==null&&c!=null)app=c.getApplicationContext();}

    /** This phone's permanent device ID, made the first time it is needed. */
    static synchronized String id(Context c){
        init(c);SharedPreferences p=c.getSharedPreferences(PREFS,0);String id=p.getString("id","");
        if(DeviceSigning.safe(id))return id;
        id=UUID.randomUUID().toString();p.edit().putString("id",id).commit();return id;
    }

    /** The chosen name, or the phone's own name. */
    static String name(Context c){
        String saved=DeviceSigning.clean(c.getSharedPreferences(PREFS,0).getString("name",""));
        if(!saved.isEmpty())return saved;
        String own="";
        try{own=android.provider.Settings.Global.getString(c.getContentResolver(),"device_name");}catch(RuntimeException ignored){}
        own=DeviceSigning.clean(own==null?"":own);
        if(own.isEmpty())own=DeviceSigning.clean(Build.MANUFACTURER+" "+Build.MODEL);
        return own.isEmpty()?"AMP Verse phone":own;
    }

    /** Saves a new name. Servers learn it the next time the phone connects. */
    static String rename(Context c,String name)throws IOException{
        String clean=DeviceSigning.clean(name);if(clean.isEmpty())throw new IOException("Give this phone a name.");
        if(!c.getSharedPreferences(PREFS,0).edit().putString("name",clean).commit())throw new IOException("The name couldn't be saved.");
        synchronized(DeviceKey.class){nameGeneration++;tried.clear();paired.clear();}
        return clean;
    }

    private static synchronized KeyPair pair()throws GeneralSecurityException,IOException{
        KeyStore store=KeyStore.getInstance("AndroidKeyStore");store.load(null);
        if(store.containsAlias(ALIAS)){
            KeyStore.Entry entry=store.getEntry(ALIAS,null);
            if(entry instanceof KeyStore.PrivateKeyEntry){KeyStore.PrivateKeyEntry key=(KeyStore.PrivateKeyEntry)entry;return new KeyPair(key.getCertificate().getPublicKey(),key.getPrivateKey());}
        }
        KeyPairGenerator generator=KeyPairGenerator.getInstance(KeyProperties.KEY_ALGORITHM_EC,"AndroidKeyStore");
        generator.initialize(new KeyGenParameterSpec.Builder(ALIAS,KeyProperties.PURPOSE_SIGN)
            .setAlgorithmParameterSpec(new java.security.spec.ECGenParameterSpec("secp256r1"))
            .setDigests(KeyProperties.DIGEST_SHA256).build());
        return generator.generateKeyPair();
    }

    /** Base64 SubjectPublicKeyInfo, the form the server stores. */
    static String publicKey()throws GeneralSecurityException,IOException{return Base64.encodeToString(pair().getPublic().getEncoded(),Base64.NO_WRAP);}

    /** Headers that sign one request, or none when the phone can't sign yet. */
    static Map<String,String> headers(String method,String pathAndQuery){
        Context c=app;if(c==null)return Collections.emptyMap();
        try{
            String device=id(c),nonce=UUID.randomUUID().toString();long time=System.currentTimeMillis()/1000;
            Signature signer=Signature.getInstance("SHA256withECDSA");signer.initSign(pair().getPrivate());
            signer.update(DeviceSigning.message(method,pathAndQuery,device,time,nonce).getBytes(StandardCharsets.UTF_8));
            Map<String,String> out=new LinkedHashMap<>();
            out.put("x-amp-device",device);out.put("x-amp-device-time",Long.toString(time));out.put("x-amp-device-nonce",nonce);
            out.put("x-amp-device-signature",Base64.encodeToString(signer.sign(),Base64.NO_WRAP));
            return out;
        }catch(GeneralSecurityException|IOException|RuntimeException error){return Collections.emptyMap();}
    }

    static void sign(HttpURLConnection connection,String method,String pathAndQuery){
        for(Map.Entry<String,String> header:headers(method,pathAndQuery).entrySet())connection.setRequestProperty(header.getKey(),header.getValue());
    }

    /**
     * Pairs with the server at {@code base} once per run, or again after a few
     * minutes if it didn't pair. Returns true when paired. Failures are not
     * errors: a saved password still works.
     */
    static boolean ensurePaired(Context c,String base,String server){
        return ensurePaired(c, base, server, false);
    }
    static boolean ensureReceiverPaired(Context c,String base,String server){
        return ensurePaired(c, base, server, true);
    }
    private static boolean ensurePaired(Context c,String base,String server,boolean receiverOnly){
        init(c);String key=base+"\n"+server+(receiverOnly ? "\nreceiver" : "");
        long generation;
        synchronized(DeviceKey.class){
            if(paired.contains(key))return true;
            long now=System.currentTimeMillis();
            Long last=tried.get(key);
            if(last!=null&&now-last<300000)return false;
            tried.put(key,now);
            generation=nameGeneration;
        }
        HttpURLConnection connection=null;
        try{
            byte[] body=new JSONObject().put("name",name(c)).put("public_key",publicKey()).put("platform","android").put("receiver_only",receiverOnly).toString().getBytes(StandardCharsets.UTF_8);
            connection=(HttpURLConnection)new URL(base+"/api/devices/pair").openConnection(Proxy.NO_PROXY);
            connection.setInstanceFollowRedirects(false);connection.setConnectTimeout(4000);connection.setReadTimeout(8000);
            connection.setRequestMethod("POST");connection.setDoOutput(true);connection.setRequestProperty("Content-Type","application/json");
            if(!server.isEmpty())connection.setRequestProperty("x-amp-server",server);
            sign(connection,"POST","/api/devices/pair");
            try(OutputStream out=connection.getOutputStream()){out.write(body);}
            if(connection.getResponseCode()!=200)return false;
            ByteArrayOutputStream read=new ByteArrayOutputStream();
            try(InputStream in=connection.getInputStream()){byte[] b=new byte[8192];int n;while((n=in.read(b))!=-1&&read.size()<1024*1024)read.write(b,0,n);}
            boolean ok="paired".equals(new JSONObject(read.toString(StandardCharsets.UTF_8.name())).optString("status"));
            if(ok)synchronized(DeviceKey.class){if(generation==nameGeneration)paired.add(key);}
            return ok;
        }catch(Exception error){return false;}
        finally{if(connection!=null)connection.disconnect();}
    }
}
