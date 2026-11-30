package cloud.gitwide.ampverse;
import org.json.*;
import org.junit.Test;
import static org.junit.Assert.*;
public class UpdaterReleaseTest {
 private JSONObject release(String version,boolean pre)throws Exception{return new JSONObject().put("tag_name",version).put("draft",false).put("prerelease",pre).put("assets",new JSONArray().put(new JSONObject().put("name","amp-update.json")));}
 @Test public void numericRcOrderAndStablePromotion()throws Exception{
  JSONArray feed=new JSONArray().put(release("v1.1.0-rc.9",true)).put(release("v0.3.1",false)).put(release("v1.1.0-rc.11",true));
  assertEquals("v1.1.0-rc.11",ReleaseCheck.select(feed,"1.1.0-rc.10").getString("tag_name"));
  assertNull(ReleaseCheck.select(feed,"1.1.0"));
  assertEquals("v1.1.0",ReleaseCheck.select(new JSONArray().put(release("v1.1.0",false)),"1.1.0-rc.11").getString("tag_name"));
 }
 @Test public void incompleteDraftWrongChannelAndDowngradeAreIgnored()throws Exception{
  JSONArray feed=new JSONArray().put(release("v1.1.0-rc.12",true).put("draft",true)).put(release("v1.1.0-rc.13",true).put("assets",new JSONArray())).put(release("v1.2.0-beta.1",true)).put(release("v1.1.0-rc.15",false)).put(release("v1.1.0-rc.9",true));
  assertNull(ReleaseCheck.select(feed,"1.1.0-rc.10"));
 }
 @Test public void moduleCatalogAllowsSameReleaseAndSortsRcNumerically()throws Exception{
  JSONObject first=release("v1.1.0-rc.9",true).put("assets",new JSONArray().put(new JSONObject().put("name","amp-modules.json")));
  JSONObject latest=release("v1.1.0-rc.11",true).put("assets",new JSONArray().put(new JSONObject().put("name","amp-modules.json")));
  assertEquals("v1.1.0-rc.11",ReleaseCheck.newestWithAsset(new JSONArray().put(first).put(latest),"1.1.0-rc.11","amp-modules.json",false).getString("tag_name"));
  assertNull(ReleaseCheck.newestWithAsset(new JSONArray().put(latest),"1.1.0","amp-modules.json",false));
 }


 @Test public void pagedCatalogHandlesFeedLargerThanOneMiBWithoutOneLargeResponse()throws Exception{
  java.util.List<String> urls=new java.util.ArrayList<>();String padding="x".repeat(60000);
  JSONObject chosen=ReleaseCheck.newestPaged(url->{urls.add(url);int page=Integer.parseInt(url.substring(url.lastIndexOf('=')+1));JSONArray rows=new JSONArray();for(int n=0;n<5;n++)rows.put(release("v1.1.0-rc."+(page*5+n+1),true).put("body",padding).put("assets",new JSONArray().put(new JSONObject().put("name","amp-modules.json"))));String body=rows.toString();assertTrue(body.length()<1048576);return body;},"1.1.0-rc.22","amp-modules.json",false,20);
  assertEquals(4,urls.size());assertTrue(urls.get(0).endsWith("per_page=5&page=1"));assertEquals("v1.1.0-rc.25",chosen.getString("tag_name"));
 }
 @Test public void pagedSelectionUsesVersionRatherThanPublicationOrderAndStopsAtEnd()throws Exception{
  java.util.concurrent.atomic.AtomicInteger reads=new java.util.concurrent.atomic.AtomicInteger();
  JSONObject chosen=ReleaseCheck.newestPaged(url->{int page=reads.incrementAndGet();JSONArray rows=new JSONArray();if(page==1)for(int n=0;n<5;n++)rows.put(release("v1.1.0-rc."+(30-n),true));else rows.put(release("v1.1.0-rc.40",true));return rows.toString();},"1.1.0-rc.22","amp-update.json",true,100);
  assertEquals(2,reads.get());assertEquals("v1.1.0-rc.40",chosen.getString("tag_name"));
 }
 @Test public void failedPageIsNotRetriedOrReplacedWithStaleCatalog()throws Exception{
  java.util.concurrent.atomic.AtomicInteger reads=new java.util.concurrent.atomic.AtomicInteger();
  try{ReleaseCheck.newestPaged(url->{reads.incrementAndGet();throw new java.io.IOException("offline");},"1.1.0-rc.22","amp-modules.json",false,20);fail("Must expose download failure");}catch(java.io.IOException expected){assertEquals("offline",expected.getMessage());}
  assertEquals(1,reads.get());
 }
}
