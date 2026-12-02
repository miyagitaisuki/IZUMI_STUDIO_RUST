"""Plugin interfaces, hot-swappable registry, and local providers for IMEJI v2."""

from .audio_acestep import AceStepVulkanProvider, extract_wav_from_multipart
from .audio_audioldm2 import AudioLDM2Provider
from .audio_dsp_provider import DSPSynthProvider
from .audio_musicgen import IsolatedAudioWorkerProxy, MusicGenSmallProvider
from .base import (
    AudioProvider,
    AudioRequest,
    AudioResult,
    BaseProvider,
    ImageProvider,
    ImageRequest,
    ImageResult,
    ProviderCapabilities,
)
from .image_sd_cpp import SDCppVulkanProvider
from .mock_providers import MockAudioProvider, MockImageProvider
from .registry import PluginRegistry

__all__ = [
    "AceStepVulkanProvider",
    "AudioLDM2Provider",
    "AudioProvider",
    "AudioRequest",
    "AudioResult",
    "BaseProvider",
    "DSPSynthProvider",
    "ImageProvider",
    "ImageRequest",
    "ImageResult",
    "IsolatedAudioWorkerProxy",
    "MockAudioProvider",
    "MockImageProvider",
    "MusicGenSmallProvider",
    "PluginRegistry",
    "ProviderCapabilities",
    "SDCppVulkanProvider",
    "extract_wav_from_multipart",
]
