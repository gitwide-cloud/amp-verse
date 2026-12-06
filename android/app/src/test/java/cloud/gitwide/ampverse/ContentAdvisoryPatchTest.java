package cloud.gitwide.ampverse;
import static org.junit.Assert.*;
import org.json.*;
import org.junit.Test;
public final class ContentAdvisoryPatchTest {
  @Test public void manualChangePreservesEveryOtherPreparationField()throws Exception{
    JSONObject original=new JSONObject("{\"source_sha256\":\"source\",\"cue_in\":12,\"loudness\":{\"integrated_lufs\":-18},\"energy_profile\":{\"curve\":[0.2,0.8]},\"manual_cues\":[{\"seconds\":8}]}" );
    String before=original.toString();JSONObject edited=ContentAdvisory.withManual(original,"Explicit");
    assertEquals(before,original.toString());assertTrue(ContentAdvisory.onlyManualChanged(original,edited));
    for(String key:new String[]{"cue_in","source_sha256","loudness","energy_profile","manual_cues"}){
      JSONObject changed=new JSONObject(edited.toString());changed.remove(key);assertFalse(key,ContentAdvisory.onlyManualChanged(original,changed));
    }
  }
  @Test public void legacyNestedMarkingIsPreservedAndCanonicalManualChoiceWins()throws Exception{
    JSONObject old=new JSONObject("{\"extensions\":{\"content_advisory\":\"Clean\",\"artist\":\"Artist\"}}" );
    JSONObject edited=ContentAdvisory.withManual(old,"Explicit");assertTrue(ContentAdvisory.isKnownClean(old));assertTrue(ContentAdvisory.isKnownExplicit(edited));assertTrue(ContentAdvisory.onlyManualChanged(old,edited));
  }
  @Test public void equivalentNumbersDoNotHideChangesToLargeRevisionNumbers()throws Exception{
    JSONObject old=new JSONObject("{\"cue_in\":1.0,\"revision\":9007199254740993}"),same=new JSONObject("{\"content_advisory\":\"Clean\",\"revision\":9007199254740993,\"cue_in\":1}" );
    assertTrue(ContentAdvisory.onlyManualChanged(old,same));same.put("revision",9007199254740992L);assertFalse(ContentAdvisory.onlyManualChanged(old,same));
  }
  @Test public void invalidMarkingsAndOtherMetadataAreRejected()throws Exception{
    JSONObject old=new JSONObject();assertThrows(IllegalArgumentException.class,()->ContentAdvisory.withManual(old,"Maybe"));
    assertFalse(ContentAdvisory.onlyManualChanged(old,new JSONObject().put("content_advisory",JSONObject.NULL)));
    assertFalse(ContentAdvisory.onlyManualChanged(old,new JSONObject().put("content_advisory","Clean").put("bpm",128)));
  }
}
