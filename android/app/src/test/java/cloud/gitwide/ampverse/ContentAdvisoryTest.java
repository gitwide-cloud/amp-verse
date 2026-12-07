package cloud.gitwide.ampverse;

import static org.junit.Assert.*;
import org.json.JSONObject;
import org.junit.Test;

public class ContentAdvisoryTest {
    @Test public void stagedContentAdmissionMatchesAllPolicyAndManualOverrideStates()throws Exception {
        JSONObject any=new JSONObject(),avoid=new JSONObject("{\"filters\":[{\"type\":\"Flag\",\"field\":\"AvoidExplicit\",\"value\":true}]}"),clean=new JSONObject("{\"filters\":[{\"type\":\"Flag\",\"field\":\"Clean\",\"value\":true}]}");
        assertFalse(PhoneSmartRules.requiresContent(any));assertTrue(PhoneSmartRules.requiresContent(avoid));assertTrue(PhoneSmartRules.requiresContent(clean));
        for(String label:new String[]{"Clean","Explicit","Unknown"}){
            JSONObject prep=new JSONObject().put("content_advisory",label);
            assertTrue(PhoneSmartRules.allowsContent(prep,any));
            assertEquals(!label.equals("Explicit"),PhoneSmartRules.allowsContent(prep,avoid));
            assertEquals(label.equals("Clean"),PhoneSmartRules.allowsContent(prep,clean));
        }
        JSONObject prep=new JSONObject("{\"embedded_tags\":{\"ParentalAdvisory\":[\"2\"]},\"content_advisory\":\"Explicit\"}");
        assertFalse(PhoneSmartRules.allowsContent(prep,clean));assertFalse(PhoneSmartRules.allowsContent(prep,avoid));
        prep.put("content_advisory",JSONObject.NULL);assertFalse(PhoneSmartRules.allowsContent(prep,clean));assertTrue(PhoneSmartRules.allowsContent(prep,avoid));
        clean.getJSONArray("filters").getJSONObject(0).put("value",false);assertTrue(PhoneSmartRules.allowsContent(prep,clean));
        avoid.getJSONArray("filters").getJSONObject(0).put("value",false);assertFalse(PhoneSmartRules.allowsContent(prep,avoid));
        prep.put("content_advisory","Explicit");assertTrue(PhoneSmartRules.allowsContent(prep,avoid));
    }
    @Test public void malformedContentRuleCannotAdmitButUnrelatedFiltersAreNotReevaluated()throws Exception {
        JSONObject prep=new JSONObject().put("content_advisory","Clean"),rules=new JSONObject("{\"filters\":[{\"type\":\"Flag\",\"field\":\"Clean\",\"value\":true}]}");
        JSONObject filter=rules.getJSONArray("filters").getJSONObject(0);
        filter.put("value","true");assertFalse(PhoneSmartRules.allowsContent(prep,rules));
        filter.put("value",true).put("type","Text");assertFalse(PhoneSmartRules.allowsContent(prep,rules));
        filter.put("field","Bpm");assertTrue(PhoneSmartRules.allowsContent(prep,rules));
    }
    @Test public void cleanFilterUsesDeclaredMetadataAndPreservesUnknown() throws Exception {
        assertEquals("Flag", PhoneSmartRules.kind("Clean"));
        JSONObject tags = new JSONObject("{\"embedded_tags\":{\"ParentalAdvisory\":[\"2\"]}}");
        assertTrue(PhoneSmartRules.flag(tags, "Clean"));
        tags.put("content_advisory", "Unknown");
        assertFalse(PhoneSmartRules.flag(tags, "Clean"));
        tags.put("content_advisory", "Explicit");
        assertFalse(PhoneSmartRules.flag(tags, "Clean"));
        tags.put("content_advisory", "Clean");
        assertTrue(PhoneSmartRules.flag(tags, "Clean"));
        tags.put("content_advisory", "clean");
        assertFalse(PhoneSmartRules.flag(tags, "Clean"));
        assertFalse(PhoneSmartRules.flag(new JSONObject("{\"title\":\"Clean radio edit\"}"), "Clean"));
    }
    @Test public void conflictingAndUntypedTagsNeverProveClean() throws Exception {
        for (String array : new String[]{"[]", "[2]", "[\"0\"]", "[\"2\",\"1\"]", "[\"2\",\"unrated\"]"}) {
            JSONObject p = new JSONObject("{\"embedded_tags\":{\"ParentalAdvisory\":" + array + "}}");
            assertFalse(array, ContentAdvisory.isKnownClean(p));
        }
        assertTrue(ContentAdvisory.isKnownClean(new JSONObject("{\"extensions\":{\"content_advisory\":\"Clean\"}}")));
        assertFalse(ContentAdvisory.isKnownClean(new JSONObject("{\"extensions\":{\"content_advisory\":\"Clean\"},\"content_advisory\":\"Unknown\"}")));
    }
}
