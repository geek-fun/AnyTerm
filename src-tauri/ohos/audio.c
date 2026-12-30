// Keep the platform's stream types and callback ABI checked by the SDK headers.
#include <ohaudio/native_audiostreambuilder.h>
#include <ohaudio/native_audiocapturer.h>
#include <ohaudio/native_audiorenderer.h>

extern void anyterm_capture(void *context, const void *data, int32_t length);
extern void anyterm_render(void *context, void *data, int32_t length);

static void capture(OH_AudioCapturer *stream, void *context, void *data, int32_t length) {
    (void)stream;
    anyterm_capture(context, data, length);
}

static OH_AudioData_Callback_Result render(OH_AudioRenderer *stream, void *context,
                                          void *data, int32_t length) {
    (void)stream;
    anyterm_render(context, data, length);
    return AUDIO_DATA_CALLBACK_RESULT_VALID;
}

void *anyterm_start_audio(void *context, int input, int rate, int channels) {
    OH_AudioStreamBuilder *builder = NULL;
    void *stream = NULL;
    if (OH_AudioStreamBuilder_Create(&builder,
            input ? AUDIOSTREAM_TYPE_CAPTURER : AUDIOSTREAM_TYPE_RENDERER)) return NULL;
    if (OH_AudioStreamBuilder_SetSamplingRate(builder, rate) ||
        OH_AudioStreamBuilder_SetChannelCount(builder, channels) ||
        OH_AudioStreamBuilder_SetSampleFormat(builder, AUDIOSTREAM_SAMPLE_S16LE)) goto done;
    if (input) {
        OH_AudioCapturer *mic = NULL;
        if (OH_AudioStreamBuilder_SetCapturerInfo(builder, AUDIOSTREAM_SOURCE_TYPE_MIC) ||
            OH_AudioStreamBuilder_SetCapturerReadDataCallback(builder, capture, context) ||
            OH_AudioStreamBuilder_GenerateCapturer(builder, &mic)) goto done;
        if (OH_AudioCapturer_Start(mic)) OH_AudioCapturer_Release(mic);
        else stream = mic;
    } else {
        OH_AudioRenderer *speaker = NULL;
        if (OH_AudioStreamBuilder_SetRendererInfo(builder, AUDIOSTREAM_USAGE_MUSIC) ||
            OH_AudioStreamBuilder_SetRendererWriteDataCallback(builder, render, context) ||
            OH_AudioStreamBuilder_GenerateRenderer(builder, &speaker)) goto done;
        if (OH_AudioRenderer_Start(speaker)) OH_AudioRenderer_Release(speaker);
        else stream = speaker;
    }
done:
    OH_AudioStreamBuilder_Destroy(builder);
    return stream;
}

void anyterm_stop_audio(void *stream, int input) {
    if (input) {
        OH_AudioCapturer_Stop(stream);
        OH_AudioCapturer_Release(stream);
    } else {
        OH_AudioRenderer_Stop(stream);
        OH_AudioRenderer_Release(stream);
    }
}
