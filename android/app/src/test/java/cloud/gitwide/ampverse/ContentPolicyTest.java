package cloud.gitwide.ampverse;
import static org.junit.Assert.*;
import org.json.*;
import org.junit.Test;
public final class ContentPolicyTest {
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
