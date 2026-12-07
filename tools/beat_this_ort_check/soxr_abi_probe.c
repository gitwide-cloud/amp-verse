/* Developer ABI check against the installed native header; no DSP copied. */
#include <stddef.h>
#include <stdio.h>
#include <soxr.h>
int main(void) {
  printf("{\"io_size\":%zu,\"io_align\":%zu,\"io_offsets\":[%zu,%zu,%zu,%zu,%zu],", sizeof(soxr_io_spec_t), _Alignof(soxr_io_spec_t), offsetof(soxr_io_spec_t,itype), offsetof(soxr_io_spec_t,otype), offsetof(soxr_io_spec_t,scale), offsetof(soxr_io_spec_t,e), offsetof(soxr_io_spec_t,flags));
  printf("\"quality_size\":%zu,\"quality_align\":%zu,\"quality_offsets\":[%zu,%zu,%zu,%zu,%zu,%zu],", sizeof(soxr_quality_spec_t), _Alignof(soxr_quality_spec_t), offsetof(soxr_quality_spec_t,precision), offsetof(soxr_quality_spec_t,phase_response), offsetof(soxr_quality_spec_t,passband_end), offsetof(soxr_quality_spec_t,stopband_begin), offsetof(soxr_quality_spec_t,e), offsetof(soxr_quality_spec_t,flags));
  printf("\"enum_size\":%zu,\"ulong_size\":%zu,\"float64_split\":%d,\"hq\":%lu,\"version\":\"%s\"}\n",sizeof(soxr_datatype_t),sizeof(unsigned long),(int)SOXR_FLOAT64_S,(unsigned long)SOXR_HQ,soxr_version());
  return 0;
}
