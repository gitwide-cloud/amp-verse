package cloud.gitwide.ampverse;
import java.io.IOException;
import java.net.Proxy;
import java.util.concurrent.TimeUnit;
import okhttp3.*;
/** Exact-resource public Library reads: no control password, redirects or proxies. */
final class PrivateLibraryHttp {
 private static final OkHttpClient TRANSPORT=new OkHttpClient.Builder().proxy(Proxy.NO_PROXY).followRedirects(false).followSslRedirects(false)
  .retryOnConnectionFailure(false).connectionPool(new ConnectionPool(4,30,TimeUnit.SECONDS))
  .connectTimeout(5,TimeUnit.SECONDS).readTimeout(20,TimeUnit.SECONDS).build();
 static OkHttpClient create(String baseAddress,String password,String server,String library,String targetAddress){
  HttpUrl base=HttpUrl.get(baseAddress),target=HttpUrl.get(targetAddress);
  return TRANSPORT.newBuilder()
   .addInterceptor(chain->{
    if(!LibraryReadPolicy.anonymous(chain.request().method(),target.encodedPath())
     ||server.isEmpty()||library.isEmpty()||!base.scheme().equals(target.scheme())
     ||!base.host().equals(target.host())||base.port()!=target.port()||!target.username().isEmpty()||!target.password().isEmpty()
     ||!(target.encodedPath().equals("/api/player/audio")||target.encodedPath().equals("/api/player/metadata"))||!library.equals(target.queryParameter("library_id"))
     ||!target.equals(chain.request().url()))throw new IOException("Private library source left its selected authority");
    if(chain.call().isCanceled())throw new IOException("Library file request cancelled");
    PrivateLibraryIdentity.verify(base,server,library);
    if(chain.call().isCanceled())throw new IOException("Library file request cancelled; password was not sent");
    return chain.proceed(chain.request().newBuilder().removeHeader("x-amp-password").header("x-amp-server",server).header("x-amp-library",library).build());
   }).build();
 }
}
