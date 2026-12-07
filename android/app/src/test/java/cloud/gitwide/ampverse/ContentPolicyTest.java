package cloud.gitwide.ampverse;
import static org.junit.Assert.*;
import org.json.*;
import org.junit.Test;
public final class ContentPolicyTest {
  @Test public void presetsMatchTheSharedPortableContract()throws Exception{
    java.io.InputStream stream=ContentPolicyTest.class.getResourceAsStream("/content_presets.json");assertNotNull(stream);
    String packed;try(java.io.InputStream input=stream){java.io.ByteArrayOutputStream bytes=new java.io.ByteArrayOutputStream();byte[] block=new byte[1024];for(int n;(n=input.read(block))!=-1;)bytes.write(block,0,n);packed=new String(bytes.toByteArray(),java.nio.charset.StandardCharsets.UTF_8);}
    JSONArray contract=new JSONArray(packed);assertEquals(ContentPolicy.PRESETS.length,contract.length());
    for(int i=0;i<contract.length();i++){
      JSONObject document=new JSONObject().put("name","Saved draft").put("filters",new JSONArray());ContentPolicy.applyPreset(document,i);
      assertEquals(contract.getJSONObject(i).getString("name"),ContentPolicy.PRESETS[i]);assertEquals(contract.getJSONObject(i).getJSONArray("filters").toString(),document.getJSONArray("filters").toString());assertEquals("Saved draft",document.getString("name"));
    }
  }
  @Test public void avoidsExplicitWithoutPretendingUnknownIsClean()throws Exception{
    for(String classification:new String[]{"Clean","Explicit","Unknown"}){
      JSONObject prep=new JSONObject().put("content_advisory",classification);
      assertEquals(classification.equals("Clean"),ContentAdvisory.isKnownClean(prep));
      assertEquals(classification.equals("Explicit"),ContentAdvisory.isKnownExplicit(prep));
      assertEquals(!classification.equals("Explicit"),PhoneSmartRules.flag(prep,"AvoidExplicit"));
    }
    JSONObject mixed=new JSONObject().put("embedded_tags",new JSONObject().put("ParentalAdvisory",new JSONArray("[\"2\",\"1\"]")));
    assertFalse(ContentAdvisory.isKnownClean(mixed));assertFalse(ContentAdvisory.isKnownExplicit(mixed));
    mixed.put("content_advisory","Unknown");assertFalse(ContentAdvisory.isKnownExplicit(mixed));
  }
  @Test public void onePolicyViewPreservesRulesAndRaisesVersion()throws Exception{
    JSONObject document=new JSONObject().put("filters",new JSONArray("[{\"type\":\"Text\",\"field\":\"Artist\",\"terms\":\"Example\",\"exact\":true}]"));
    String original=document.getJSONArray("filters").get(0).toString();
    for(int policy:new int[]{1,2,0}){
      ContentPolicy.apply(document,policy);assertEquals(policy,ContentPolicy.selected(document));
      assertEquals(original,document.getJSONArray("filters").get(0).toString());
      if(policy==1)assertEquals(5,PhoneSmartRules.requiredVersion(document));
    }
    document.getJSONArray("filters").put(new JSONObject().put("type","Flag").put("field","Clean").put("value",false));
    assertEquals(-1,ContentPolicy.selected(document));
  }
}
