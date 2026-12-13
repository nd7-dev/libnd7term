//! ABI layout verification tests for `nd7term-vt-abi`.
//!
//! Expectations derived from Ghostty's `src/terminal/c/abi/aarch64-macos.json`
//! and `x86_64-linux-gnu.json` (identical across all 217 public types)
//! at tag `vt-1.1.0` (commit `58deb5fb92503433c9da25047f9e7932b0ef1a2c`, MIT).

#![cfg(target_pointer_width = "64")]

use core::mem::{align_of, offset_of, size_of};
use nd7term_vt_abi::types::*;

#[test]
fn verify_all_struct_layouts() {
    assert_eq!(size_of::<GhosttyAllocator>(), 16, "GhosttyAllocator size");
    assert_eq!(align_of::<GhosttyAllocator>(), 8, "GhosttyAllocator align");
    assert_eq!(
        offset_of!(GhosttyAllocator, ctx),
        0,
        "GhosttyAllocator.ctx offset"
    );
    assert_eq!(
        offset_of!(GhosttyAllocator, vtable),
        8,
        "GhosttyAllocator.vtable offset"
    );
    assert_eq!(
        size_of::<GhosttyAllocatorVtable>(),
        64,
        "GhosttyAllocatorVtable size"
    );
    assert_eq!(
        align_of::<GhosttyAllocatorVtable>(),
        8,
        "GhosttyAllocatorVtable align"
    );
    assert_eq!(
        offset_of!(GhosttyAllocatorVtable, alloc),
        0,
        "GhosttyAllocatorVtable.alloc offset"
    );
    assert_eq!(
        offset_of!(GhosttyAllocatorVtable, resize),
        8,
        "GhosttyAllocatorVtable.resize offset"
    );
    assert_eq!(
        offset_of!(GhosttyAllocatorVtable, remap),
        16,
        "GhosttyAllocatorVtable.remap offset"
    );
    assert_eq!(
        offset_of!(GhosttyAllocatorVtable, free),
        24,
        "GhosttyAllocatorVtable.free offset"
    );
    assert_eq!(
        offset_of!(GhosttyAllocatorVtable, reserved),
        32,
        "GhosttyAllocatorVtable.reserved offset"
    );
    assert_eq!(size_of::<GhosttyBuffer>(), 24, "GhosttyBuffer size");
    assert_eq!(align_of::<GhosttyBuffer>(), 8, "GhosttyBuffer align");
    assert_eq!(
        offset_of!(GhosttyBuffer, ptr),
        0,
        "GhosttyBuffer.ptr offset"
    );
    assert_eq!(
        offset_of!(GhosttyBuffer, cap),
        8,
        "GhosttyBuffer.cap offset"
    );
    assert_eq!(
        offset_of!(GhosttyBuffer, len),
        16,
        "GhosttyBuffer.len offset"
    );
    assert_eq!(size_of::<GhosttyCellsView>(), 16, "GhosttyCellsView size");
    assert_eq!(align_of::<GhosttyCellsView>(), 8, "GhosttyCellsView align");
    assert_eq!(
        offset_of!(GhosttyCellsView, ptr),
        0,
        "GhosttyCellsView.ptr offset"
    );
    assert_eq!(
        offset_of!(GhosttyCellsView, len),
        8,
        "GhosttyCellsView.len offset"
    );
    assert_eq!(
        size_of::<GhosttyClipboardContent>(),
        32,
        "GhosttyClipboardContent size"
    );
    assert_eq!(
        align_of::<GhosttyClipboardContent>(),
        8,
        "GhosttyClipboardContent align"
    );
    assert_eq!(
        offset_of!(GhosttyClipboardContent, mime),
        0,
        "GhosttyClipboardContent.mime offset"
    );
    assert_eq!(
        offset_of!(GhosttyClipboardContent, data),
        16,
        "GhosttyClipboardContent.data offset"
    );
    assert_eq!(
        size_of::<GhosttyClipboardRead>(),
        72,
        "GhosttyClipboardRead size"
    );
    assert_eq!(
        align_of::<GhosttyClipboardRead>(),
        8,
        "GhosttyClipboardRead align"
    );
    assert_eq!(
        offset_of!(GhosttyClipboardRead, location),
        0,
        "GhosttyClipboardRead.location offset"
    );
    assert_eq!(
        offset_of!(GhosttyClipboardRead, mimes),
        8,
        "GhosttyClipboardRead.mimes offset"
    );
    assert_eq!(
        offset_of!(GhosttyClipboardRead, mimes_len),
        16,
        "GhosttyClipboardRead.mimes_len offset"
    );
    assert_eq!(
        offset_of!(GhosttyClipboardRead, list),
        24,
        "GhosttyClipboardRead.list offset"
    );
    assert_eq!(
        offset_of!(GhosttyClipboardRead, name),
        32,
        "GhosttyClipboardRead.name offset"
    );
    assert_eq!(
        offset_of!(GhosttyClipboardRead, granted),
        48,
        "GhosttyClipboardRead.granted offset"
    );
    assert_eq!(
        offset_of!(GhosttyClipboardRead, can_remember),
        49,
        "GhosttyClipboardRead.can_remember offset"
    );
    assert_eq!(
        offset_of!(GhosttyClipboardRead, ctx),
        56,
        "GhosttyClipboardRead.ctx offset"
    );
    assert_eq!(
        offset_of!(GhosttyClipboardRead, reply),
        64,
        "GhosttyClipboardRead.reply offset"
    );
    assert_eq!(
        size_of::<GhosttyClipboardReadReply>(),
        56,
        "GhosttyClipboardReadReply size"
    );
    assert_eq!(
        align_of::<GhosttyClipboardReadReply>(),
        8,
        "GhosttyClipboardReadReply align"
    );
    assert_eq!(
        offset_of!(GhosttyClipboardReadReply, size),
        0,
        "GhosttyClipboardReadReply.size offset"
    );
    assert_eq!(
        offset_of!(GhosttyClipboardReadReply, result),
        8,
        "GhosttyClipboardReadReply.result offset"
    );
    assert_eq!(
        offset_of!(GhosttyClipboardReadReply, contents),
        16,
        "GhosttyClipboardReadReply.contents offset"
    );
    assert_eq!(
        offset_of!(GhosttyClipboardReadReply, contents_len),
        24,
        "GhosttyClipboardReadReply.contents_len offset"
    );
    assert_eq!(
        offset_of!(GhosttyClipboardReadReply, available),
        32,
        "GhosttyClipboardReadReply.available offset"
    );
    assert_eq!(
        offset_of!(GhosttyClipboardReadReply, available_len),
        40,
        "GhosttyClipboardReadReply.available_len offset"
    );
    assert_eq!(
        offset_of!(GhosttyClipboardReadReply, remember),
        48,
        "GhosttyClipboardReadReply.remember offset"
    );
    assert_eq!(
        size_of::<GhosttyClipboardWrite>(),
        64,
        "GhosttyClipboardWrite size"
    );
    assert_eq!(
        align_of::<GhosttyClipboardWrite>(),
        8,
        "GhosttyClipboardWrite align"
    );
    assert_eq!(
        offset_of!(GhosttyClipboardWrite, location),
        0,
        "GhosttyClipboardWrite.location offset"
    );
    assert_eq!(
        offset_of!(GhosttyClipboardWrite, contents),
        8,
        "GhosttyClipboardWrite.contents offset"
    );
    assert_eq!(
        offset_of!(GhosttyClipboardWrite, contents_len),
        16,
        "GhosttyClipboardWrite.contents_len offset"
    );
    assert_eq!(
        offset_of!(GhosttyClipboardWrite, name),
        24,
        "GhosttyClipboardWrite.name offset"
    );
    assert_eq!(
        offset_of!(GhosttyClipboardWrite, granted),
        40,
        "GhosttyClipboardWrite.granted offset"
    );
    assert_eq!(
        offset_of!(GhosttyClipboardWrite, can_remember),
        41,
        "GhosttyClipboardWrite.can_remember offset"
    );
    assert_eq!(
        offset_of!(GhosttyClipboardWrite, ctx),
        48,
        "GhosttyClipboardWrite.ctx offset"
    );
    assert_eq!(
        offset_of!(GhosttyClipboardWrite, reply),
        56,
        "GhosttyClipboardWrite.reply offset"
    );
    assert_eq!(
        size_of::<GhosttyClipboardWriteReply>(),
        16,
        "GhosttyClipboardWriteReply size"
    );
    assert_eq!(
        align_of::<GhosttyClipboardWriteReply>(),
        8,
        "GhosttyClipboardWriteReply align"
    );
    assert_eq!(
        offset_of!(GhosttyClipboardWriteReply, size),
        0,
        "GhosttyClipboardWriteReply.size offset"
    );
    assert_eq!(
        offset_of!(GhosttyClipboardWriteReply, result),
        8,
        "GhosttyClipboardWriteReply.result offset"
    );
    assert_eq!(
        offset_of!(GhosttyClipboardWriteReply, remember),
        12,
        "GhosttyClipboardWriteReply.remember offset"
    );
    assert_eq!(
        size_of::<GhosttyCodepointBuffer>(),
        24,
        "GhosttyCodepointBuffer size"
    );
    assert_eq!(
        align_of::<GhosttyCodepointBuffer>(),
        8,
        "GhosttyCodepointBuffer align"
    );
    assert_eq!(
        offset_of!(GhosttyCodepointBuffer, ptr),
        0,
        "GhosttyCodepointBuffer.ptr offset"
    );
    assert_eq!(
        offset_of!(GhosttyCodepointBuffer, cap),
        8,
        "GhosttyCodepointBuffer.cap offset"
    );
    assert_eq!(
        offset_of!(GhosttyCodepointBuffer, len),
        16,
        "GhosttyCodepointBuffer.len offset"
    );
    assert_eq!(size_of::<GhosttyCodepoints>(), 16, "GhosttyCodepoints size");
    assert_eq!(
        align_of::<GhosttyCodepoints>(),
        8,
        "GhosttyCodepoints align"
    );
    assert_eq!(
        offset_of!(GhosttyCodepoints, ptr),
        0,
        "GhosttyCodepoints.ptr offset"
    );
    assert_eq!(
        offset_of!(GhosttyCodepoints, len),
        8,
        "GhosttyCodepoints.len offset"
    );
    assert_eq!(
        size_of::<GhosttyColorPaletteMask>(),
        32,
        "GhosttyColorPaletteMask size"
    );
    assert_eq!(
        align_of::<GhosttyColorPaletteMask>(),
        8,
        "GhosttyColorPaletteMask align"
    );
    assert_eq!(
        offset_of!(GhosttyColorPaletteMask, bits),
        0,
        "GhosttyColorPaletteMask.bits offset"
    );
    assert_eq!(size_of::<GhosttyColorRgb>(), 3, "GhosttyColorRgb size");
    assert_eq!(align_of::<GhosttyColorRgb>(), 1, "GhosttyColorRgb align");
    assert_eq!(
        offset_of!(GhosttyColorRgb, r),
        0,
        "GhosttyColorRgb.r offset"
    );
    assert_eq!(
        offset_of!(GhosttyColorRgb, g),
        1,
        "GhosttyColorRgb.g offset"
    );
    assert_eq!(
        offset_of!(GhosttyColorRgb, b),
        2,
        "GhosttyColorRgb.b offset"
    );
    assert_eq!(
        size_of::<GhosttyColorX11Entry>(),
        16,
        "GhosttyColorX11Entry size"
    );
    assert_eq!(
        align_of::<GhosttyColorX11Entry>(),
        8,
        "GhosttyColorX11Entry align"
    );
    assert_eq!(
        offset_of!(GhosttyColorX11Entry, name),
        0,
        "GhosttyColorX11Entry.name offset"
    );
    assert_eq!(
        offset_of!(GhosttyColorX11Entry, color),
        8,
        "GhosttyColorX11Entry.color offset"
    );
    assert_eq!(
        size_of::<GhosttyDeviceAttributes>(),
        160,
        "GhosttyDeviceAttributes size"
    );
    assert_eq!(
        align_of::<GhosttyDeviceAttributes>(),
        8,
        "GhosttyDeviceAttributes align"
    );
    assert_eq!(
        offset_of!(GhosttyDeviceAttributes, primary),
        0,
        "GhosttyDeviceAttributes.primary offset"
    );
    assert_eq!(
        offset_of!(GhosttyDeviceAttributes, secondary),
        144,
        "GhosttyDeviceAttributes.secondary offset"
    );
    assert_eq!(
        offset_of!(GhosttyDeviceAttributes, tertiary),
        152,
        "GhosttyDeviceAttributes.tertiary offset"
    );
    assert_eq!(
        size_of::<GhosttyDeviceAttributesPrimary>(),
        144,
        "GhosttyDeviceAttributesPrimary size"
    );
    assert_eq!(
        align_of::<GhosttyDeviceAttributesPrimary>(),
        8,
        "GhosttyDeviceAttributesPrimary align"
    );
    assert_eq!(
        offset_of!(GhosttyDeviceAttributesPrimary, conformance_level),
        0,
        "GhosttyDeviceAttributesPrimary.conformance_level offset"
    );
    assert_eq!(
        offset_of!(GhosttyDeviceAttributesPrimary, features),
        2,
        "GhosttyDeviceAttributesPrimary.features offset"
    );
    assert_eq!(
        offset_of!(GhosttyDeviceAttributesPrimary, num_features),
        136,
        "GhosttyDeviceAttributesPrimary.num_features offset"
    );
    assert_eq!(
        size_of::<GhosttyDeviceAttributesSecondary>(),
        6,
        "GhosttyDeviceAttributesSecondary size"
    );
    assert_eq!(
        align_of::<GhosttyDeviceAttributesSecondary>(),
        2,
        "GhosttyDeviceAttributesSecondary align"
    );
    assert_eq!(
        offset_of!(GhosttyDeviceAttributesSecondary, device_type),
        0,
        "GhosttyDeviceAttributesSecondary.device_type offset"
    );
    assert_eq!(
        offset_of!(GhosttyDeviceAttributesSecondary, firmware_version),
        2,
        "GhosttyDeviceAttributesSecondary.firmware_version offset"
    );
    assert_eq!(
        offset_of!(GhosttyDeviceAttributesSecondary, rom_cartridge),
        4,
        "GhosttyDeviceAttributesSecondary.rom_cartridge offset"
    );
    assert_eq!(
        size_of::<GhosttyDeviceAttributesTertiary>(),
        4,
        "GhosttyDeviceAttributesTertiary size"
    );
    assert_eq!(
        align_of::<GhosttyDeviceAttributesTertiary>(),
        4,
        "GhosttyDeviceAttributesTertiary align"
    );
    assert_eq!(
        offset_of!(GhosttyDeviceAttributesTertiary, unit_id),
        0,
        "GhosttyDeviceAttributesTertiary.unit_id offset"
    );
    assert_eq!(size_of::<GhosttyGridRef>(), 16, "GhosttyGridRef size");
    assert_eq!(align_of::<GhosttyGridRef>(), 8, "GhosttyGridRef align");
    assert_eq!(
        offset_of!(GhosttyGridRef, node),
        0,
        "GhosttyGridRef.node offset"
    );
    assert_eq!(offset_of!(GhosttyGridRef, x), 8, "GhosttyGridRef.x offset");
    assert_eq!(offset_of!(GhosttyGridRef, y), 10, "GhosttyGridRef.y offset");
    assert_eq!(
        size_of::<GhosttyKeyEventWin32>(),
        8,
        "GhosttyKeyEventWin32 size"
    );
    assert_eq!(
        align_of::<GhosttyKeyEventWin32>(),
        2,
        "GhosttyKeyEventWin32 align"
    );
    assert_eq!(
        offset_of!(GhosttyKeyEventWin32, virtual_key),
        0,
        "GhosttyKeyEventWin32.virtual_key offset"
    );
    assert_eq!(
        offset_of!(GhosttyKeyEventWin32, scan_code),
        2,
        "GhosttyKeyEventWin32.scan_code offset"
    );
    assert_eq!(
        offset_of!(GhosttyKeyEventWin32, extended),
        4,
        "GhosttyKeyEventWin32.extended offset"
    );
    assert_eq!(
        offset_of!(GhosttyKeyEventWin32, has_unicode_char),
        5,
        "GhosttyKeyEventWin32.has_unicode_char offset"
    );
    assert_eq!(
        offset_of!(GhosttyKeyEventWin32, unicode_char),
        6,
        "GhosttyKeyEventWin32.unicode_char offset"
    );
    assert_eq!(
        size_of::<GhosttyKittyGraphicsPlacementRenderInfo>(),
        56,
        "GhosttyKittyGraphicsPlacementRenderInfo size"
    );
    assert_eq!(
        align_of::<GhosttyKittyGraphicsPlacementRenderInfo>(),
        8,
        "GhosttyKittyGraphicsPlacementRenderInfo align"
    );
    assert_eq!(
        offset_of!(GhosttyKittyGraphicsPlacementRenderInfo, size),
        0,
        "GhosttyKittyGraphicsPlacementRenderInfo.size offset"
    );
    assert_eq!(
        offset_of!(GhosttyKittyGraphicsPlacementRenderInfo, pixel_width),
        8,
        "GhosttyKittyGraphicsPlacementRenderInfo.pixel_width offset"
    );
    assert_eq!(
        offset_of!(GhosttyKittyGraphicsPlacementRenderInfo, pixel_height),
        12,
        "GhosttyKittyGraphicsPlacementRenderInfo.pixel_height offset"
    );
    assert_eq!(
        offset_of!(GhosttyKittyGraphicsPlacementRenderInfo, grid_cols),
        16,
        "GhosttyKittyGraphicsPlacementRenderInfo.grid_cols offset"
    );
    assert_eq!(
        offset_of!(GhosttyKittyGraphicsPlacementRenderInfo, grid_rows),
        20,
        "GhosttyKittyGraphicsPlacementRenderInfo.grid_rows offset"
    );
    assert_eq!(
        offset_of!(GhosttyKittyGraphicsPlacementRenderInfo, viewport_col),
        24,
        "GhosttyKittyGraphicsPlacementRenderInfo.viewport_col offset"
    );
    assert_eq!(
        offset_of!(GhosttyKittyGraphicsPlacementRenderInfo, viewport_row),
        28,
        "GhosttyKittyGraphicsPlacementRenderInfo.viewport_row offset"
    );
    assert_eq!(
        offset_of!(GhosttyKittyGraphicsPlacementRenderInfo, viewport_visible),
        32,
        "GhosttyKittyGraphicsPlacementRenderInfo.viewport_visible offset"
    );
    assert_eq!(
        offset_of!(GhosttyKittyGraphicsPlacementRenderInfo, source_x),
        36,
        "GhosttyKittyGraphicsPlacementRenderInfo.source_x offset"
    );
    assert_eq!(
        offset_of!(GhosttyKittyGraphicsPlacementRenderInfo, source_y),
        40,
        "GhosttyKittyGraphicsPlacementRenderInfo.source_y offset"
    );
    assert_eq!(
        offset_of!(GhosttyKittyGraphicsPlacementRenderInfo, source_width),
        44,
        "GhosttyKittyGraphicsPlacementRenderInfo.source_width offset"
    );
    assert_eq!(
        offset_of!(GhosttyKittyGraphicsPlacementRenderInfo, source_height),
        48,
        "GhosttyKittyGraphicsPlacementRenderInfo.source_height offset"
    );
    assert_eq!(size_of::<GhosttyMimeReader>(), 16, "GhosttyMimeReader size");
    assert_eq!(
        align_of::<GhosttyMimeReader>(),
        8,
        "GhosttyMimeReader align"
    );
    assert_eq!(
        offset_of!(GhosttyMimeReader, read),
        0,
        "GhosttyMimeReader.read offset"
    );
    assert_eq!(
        offset_of!(GhosttyMimeReader, userdata),
        8,
        "GhosttyMimeReader.userdata offset"
    );
    assert_eq!(
        size_of::<GhosttyMouseEncoderSize>(),
        40,
        "GhosttyMouseEncoderSize size"
    );
    assert_eq!(
        align_of::<GhosttyMouseEncoderSize>(),
        8,
        "GhosttyMouseEncoderSize align"
    );
    assert_eq!(
        offset_of!(GhosttyMouseEncoderSize, size),
        0,
        "GhosttyMouseEncoderSize.size offset"
    );
    assert_eq!(
        offset_of!(GhosttyMouseEncoderSize, screen_width),
        8,
        "GhosttyMouseEncoderSize.screen_width offset"
    );
    assert_eq!(
        offset_of!(GhosttyMouseEncoderSize, screen_height),
        12,
        "GhosttyMouseEncoderSize.screen_height offset"
    );
    assert_eq!(
        offset_of!(GhosttyMouseEncoderSize, cell_width),
        16,
        "GhosttyMouseEncoderSize.cell_width offset"
    );
    assert_eq!(
        offset_of!(GhosttyMouseEncoderSize, cell_height),
        20,
        "GhosttyMouseEncoderSize.cell_height offset"
    );
    assert_eq!(
        offset_of!(GhosttyMouseEncoderSize, padding_top),
        24,
        "GhosttyMouseEncoderSize.padding_top offset"
    );
    assert_eq!(
        offset_of!(GhosttyMouseEncoderSize, padding_bottom),
        28,
        "GhosttyMouseEncoderSize.padding_bottom offset"
    );
    assert_eq!(
        offset_of!(GhosttyMouseEncoderSize, padding_right),
        32,
        "GhosttyMouseEncoderSize.padding_right offset"
    );
    assert_eq!(
        offset_of!(GhosttyMouseEncoderSize, padding_left),
        36,
        "GhosttyMouseEncoderSize.padding_left offset"
    );
    assert_eq!(
        size_of::<GhosttyMousePosition>(),
        8,
        "GhosttyMousePosition size"
    );
    assert_eq!(
        align_of::<GhosttyMousePosition>(),
        4,
        "GhosttyMousePosition align"
    );
    assert_eq!(
        offset_of!(GhosttyMousePosition, x),
        0,
        "GhosttyMousePosition.x offset"
    );
    assert_eq!(
        offset_of!(GhosttyMousePosition, y),
        4,
        "GhosttyMousePosition.y offset"
    );
    assert_eq!(size_of::<GhosttyPaste>(), 56, "GhosttyPaste size");
    assert_eq!(align_of::<GhosttyPaste>(), 8, "GhosttyPaste align");
    assert_eq!(
        offset_of!(GhosttyPaste, size),
        0,
        "GhosttyPaste.size offset"
    );
    assert_eq!(
        offset_of!(GhosttyPaste, location),
        8,
        "GhosttyPaste.location offset"
    );
    assert_eq!(
        offset_of!(GhosttyPaste, source),
        12,
        "GhosttyPaste.source offset"
    );
    assert_eq!(
        offset_of!(GhosttyPaste, mimes),
        16,
        "GhosttyPaste.mimes offset"
    );
    assert_eq!(
        offset_of!(GhosttyPaste, mimes_len),
        24,
        "GhosttyPaste.mimes_len offset"
    );
    assert_eq!(
        offset_of!(GhosttyPaste, reader),
        32,
        "GhosttyPaste.reader offset"
    );
    assert_eq!(
        offset_of!(GhosttyPaste, allow_unsafe),
        48,
        "GhosttyPaste.allow_unsafe offset"
    );
    assert_eq!(size_of::<GhosttyPoint>(), 24, "GhosttyPoint size");
    assert_eq!(align_of::<GhosttyPoint>(), 8, "GhosttyPoint align");
    assert_eq!(offset_of!(GhosttyPoint, tag), 0, "GhosttyPoint.tag offset");
    assert_eq!(
        offset_of!(GhosttyPoint, value),
        8,
        "GhosttyPoint.value offset"
    );
    assert_eq!(
        size_of::<GhosttyPointCoordinate>(),
        8,
        "GhosttyPointCoordinate size"
    );
    assert_eq!(
        align_of::<GhosttyPointCoordinate>(),
        4,
        "GhosttyPointCoordinate align"
    );
    assert_eq!(
        offset_of!(GhosttyPointCoordinate, x),
        0,
        "GhosttyPointCoordinate.x offset"
    );
    assert_eq!(
        offset_of!(GhosttyPointCoordinate, y),
        4,
        "GhosttyPointCoordinate.y offset"
    );
    assert_eq!(size_of::<GhosttyReader>(), 16, "GhosttyReader size");
    assert_eq!(align_of::<GhosttyReader>(), 8, "GhosttyReader align");
    assert_eq!(
        offset_of!(GhosttyReader, read),
        0,
        "GhosttyReader.read offset"
    );
    assert_eq!(
        offset_of!(GhosttyReader, userdata),
        8,
        "GhosttyReader.userdata offset"
    );
    assert_eq!(
        size_of::<GhosttyRenderStateColors>(),
        792,
        "GhosttyRenderStateColors size"
    );
    assert_eq!(
        align_of::<GhosttyRenderStateColors>(),
        8,
        "GhosttyRenderStateColors align"
    );
    assert_eq!(
        offset_of!(GhosttyRenderStateColors, size),
        0,
        "GhosttyRenderStateColors.size offset"
    );
    assert_eq!(
        offset_of!(GhosttyRenderStateColors, background),
        8,
        "GhosttyRenderStateColors.background offset"
    );
    assert_eq!(
        offset_of!(GhosttyRenderStateColors, foreground),
        11,
        "GhosttyRenderStateColors.foreground offset"
    );
    assert_eq!(
        offset_of!(GhosttyRenderStateColors, cursor),
        14,
        "GhosttyRenderStateColors.cursor offset"
    );
    assert_eq!(
        offset_of!(GhosttyRenderStateColors, cursor_has_value),
        17,
        "GhosttyRenderStateColors.cursor_has_value offset"
    );
    assert_eq!(
        offset_of!(GhosttyRenderStateColors, palette),
        18,
        "GhosttyRenderStateColors.palette offset"
    );
    assert_eq!(
        size_of::<GhosttyRenderStateCursor>(),
        24,
        "GhosttyRenderStateCursor size"
    );
    assert_eq!(
        align_of::<GhosttyRenderStateCursor>(),
        8,
        "GhosttyRenderStateCursor align"
    );
    assert_eq!(
        offset_of!(GhosttyRenderStateCursor, size),
        0,
        "GhosttyRenderStateCursor.size offset"
    );
    assert_eq!(
        offset_of!(GhosttyRenderStateCursor, viewport_has_value),
        8,
        "GhosttyRenderStateCursor.viewport_has_value offset"
    );
    assert_eq!(
        offset_of!(GhosttyRenderStateCursor, viewport_x),
        10,
        "GhosttyRenderStateCursor.viewport_x offset"
    );
    assert_eq!(
        offset_of!(GhosttyRenderStateCursor, viewport_y),
        12,
        "GhosttyRenderStateCursor.viewport_y offset"
    );
    assert_eq!(
        offset_of!(GhosttyRenderStateCursor, wide_tail),
        14,
        "GhosttyRenderStateCursor.wide_tail offset"
    );
    assert_eq!(
        offset_of!(GhosttyRenderStateCursor, visible),
        15,
        "GhosttyRenderStateCursor.visible offset"
    );
    assert_eq!(
        offset_of!(GhosttyRenderStateCursor, blinking),
        16,
        "GhosttyRenderStateCursor.blinking offset"
    );
    assert_eq!(
        offset_of!(GhosttyRenderStateCursor, password_input),
        17,
        "GhosttyRenderStateCursor.password_input offset"
    );
    assert_eq!(
        offset_of!(GhosttyRenderStateCursor, visual_style),
        20,
        "GhosttyRenderStateCursor.visual_style offset"
    );
    assert_eq!(
        size_of::<GhosttyRenderStateOverscan>(),
        4,
        "GhosttyRenderStateOverscan size"
    );
    assert_eq!(
        align_of::<GhosttyRenderStateOverscan>(),
        2,
        "GhosttyRenderStateOverscan align"
    );
    assert_eq!(
        offset_of!(GhosttyRenderStateOverscan, above),
        0,
        "GhosttyRenderStateOverscan.above offset"
    );
    assert_eq!(
        offset_of!(GhosttyRenderStateOverscan, below),
        2,
        "GhosttyRenderStateOverscan.below offset"
    );
    assert_eq!(
        size_of::<GhosttyRenderStateRowId>(),
        16,
        "GhosttyRenderStateRowId size"
    );
    assert_eq!(
        align_of::<GhosttyRenderStateRowId>(),
        8,
        "GhosttyRenderStateRowId align"
    );
    assert_eq!(
        offset_of!(GhosttyRenderStateRowId, bits),
        0,
        "GhosttyRenderStateRowId.bits offset"
    );
    assert_eq!(
        size_of::<GhosttyRenderStateRowSelection>(),
        16,
        "GhosttyRenderStateRowSelection size"
    );
    assert_eq!(
        align_of::<GhosttyRenderStateRowSelection>(),
        8,
        "GhosttyRenderStateRowSelection align"
    );
    assert_eq!(
        offset_of!(GhosttyRenderStateRowSelection, size),
        0,
        "GhosttyRenderStateRowSelection.size offset"
    );
    assert_eq!(
        offset_of!(GhosttyRenderStateRowSelection, start_x),
        8,
        "GhosttyRenderStateRowSelection.start_x offset"
    );
    assert_eq!(
        offset_of!(GhosttyRenderStateRowSelection, end_x),
        10,
        "GhosttyRenderStateRowSelection.end_x offset"
    );
    assert_eq!(size_of::<GhosttySelection>(), 40, "GhosttySelection size");
    assert_eq!(align_of::<GhosttySelection>(), 8, "GhosttySelection align");
    assert_eq!(
        offset_of!(GhosttySelection, start),
        0,
        "GhosttySelection.start offset"
    );
    assert_eq!(
        offset_of!(GhosttySelection, end),
        16,
        "GhosttySelection.end offset"
    );
    assert_eq!(
        offset_of!(GhosttySelection, rectangle),
        32,
        "GhosttySelection.rectangle offset"
    );
    assert_eq!(
        size_of::<GhosttySelectionBuffer>(),
        24,
        "GhosttySelectionBuffer size"
    );
    assert_eq!(
        align_of::<GhosttySelectionBuffer>(),
        8,
        "GhosttySelectionBuffer align"
    );
    assert_eq!(
        offset_of!(GhosttySelectionBuffer, ptr),
        0,
        "GhosttySelectionBuffer.ptr offset"
    );
    assert_eq!(
        offset_of!(GhosttySelectionBuffer, cap),
        8,
        "GhosttySelectionBuffer.cap offset"
    );
    assert_eq!(
        offset_of!(GhosttySelectionBuffer, len),
        16,
        "GhosttySelectionBuffer.len offset"
    );
    assert_eq!(
        size_of::<GhosttySelectionGestureBehaviors>(),
        12,
        "GhosttySelectionGestureBehaviors size"
    );
    assert_eq!(
        align_of::<GhosttySelectionGestureBehaviors>(),
        4,
        "GhosttySelectionGestureBehaviors align"
    );
    assert_eq!(
        offset_of!(GhosttySelectionGestureBehaviors, single_click),
        0,
        "GhosttySelectionGestureBehaviors.single_click offset"
    );
    assert_eq!(
        offset_of!(GhosttySelectionGestureBehaviors, double_click),
        4,
        "GhosttySelectionGestureBehaviors.double_click offset"
    );
    assert_eq!(
        offset_of!(GhosttySelectionGestureBehaviors, triple_click),
        8,
        "GhosttySelectionGestureBehaviors.triple_click offset"
    );
    assert_eq!(
        size_of::<GhosttySelectionGestureGeometry>(),
        16,
        "GhosttySelectionGestureGeometry size"
    );
    assert_eq!(
        align_of::<GhosttySelectionGestureGeometry>(),
        4,
        "GhosttySelectionGestureGeometry align"
    );
    assert_eq!(
        offset_of!(GhosttySelectionGestureGeometry, columns),
        0,
        "GhosttySelectionGestureGeometry.columns offset"
    );
    assert_eq!(
        offset_of!(GhosttySelectionGestureGeometry, cell_width),
        4,
        "GhosttySelectionGestureGeometry.cell_width offset"
    );
    assert_eq!(
        offset_of!(GhosttySelectionGestureGeometry, padding_left),
        8,
        "GhosttySelectionGestureGeometry.padding_left offset"
    );
    assert_eq!(
        offset_of!(GhosttySelectionGestureGeometry, screen_height),
        12,
        "GhosttySelectionGestureGeometry.screen_height offset"
    );
    assert_eq!(
        size_of::<GhosttySgrAttribute>(),
        72,
        "GhosttySgrAttribute size"
    );
    assert_eq!(
        align_of::<GhosttySgrAttribute>(),
        8,
        "GhosttySgrAttribute align"
    );
    assert_eq!(
        offset_of!(GhosttySgrAttribute, tag),
        0,
        "GhosttySgrAttribute.tag offset"
    );
    assert_eq!(
        offset_of!(GhosttySgrAttribute, value),
        8,
        "GhosttySgrAttribute.value offset"
    );
    assert_eq!(size_of::<GhosttySgrUnknown>(), 32, "GhosttySgrUnknown size");
    assert_eq!(
        align_of::<GhosttySgrUnknown>(),
        8,
        "GhosttySgrUnknown align"
    );
    assert_eq!(
        offset_of!(GhosttySgrUnknown, full_ptr),
        0,
        "GhosttySgrUnknown.full_ptr offset"
    );
    assert_eq!(
        offset_of!(GhosttySgrUnknown, full_len),
        8,
        "GhosttySgrUnknown.full_len offset"
    );
    assert_eq!(
        offset_of!(GhosttySgrUnknown, partial_ptr),
        16,
        "GhosttySgrUnknown.partial_ptr offset"
    );
    assert_eq!(
        offset_of!(GhosttySgrUnknown, partial_len),
        24,
        "GhosttySgrUnknown.partial_len offset"
    );
    assert_eq!(
        size_of::<GhosttySizeReportSize>(),
        12,
        "GhosttySizeReportSize size"
    );
    assert_eq!(
        align_of::<GhosttySizeReportSize>(),
        4,
        "GhosttySizeReportSize align"
    );
    assert_eq!(
        offset_of!(GhosttySizeReportSize, rows),
        0,
        "GhosttySizeReportSize.rows offset"
    );
    assert_eq!(
        offset_of!(GhosttySizeReportSize, columns),
        2,
        "GhosttySizeReportSize.columns offset"
    );
    assert_eq!(
        offset_of!(GhosttySizeReportSize, cell_width),
        4,
        "GhosttySizeReportSize.cell_width offset"
    );
    assert_eq!(
        offset_of!(GhosttySizeReportSize, cell_height),
        8,
        "GhosttySizeReportSize.cell_height offset"
    );
    assert_eq!(size_of::<GhosttyString>(), 16, "GhosttyString size");
    assert_eq!(align_of::<GhosttyString>(), 8, "GhosttyString align");
    assert_eq!(
        offset_of!(GhosttyString, ptr),
        0,
        "GhosttyString.ptr offset"
    );
    assert_eq!(
        offset_of!(GhosttyString, len),
        8,
        "GhosttyString.len offset"
    );
    assert_eq!(size_of::<GhosttyStyle>(), 16, "GhosttyStyle size");
    assert_eq!(align_of::<GhosttyStyle>(), 2, "GhosttyStyle align");
    assert_eq!(
        offset_of!(GhosttyStyle, fg_color),
        0,
        "GhosttyStyle.fg_color offset"
    );
    assert_eq!(
        offset_of!(GhosttyStyle, bg_color),
        4,
        "GhosttyStyle.bg_color offset"
    );
    assert_eq!(
        offset_of!(GhosttyStyle, underline_color),
        8,
        "GhosttyStyle.underline_color offset"
    );
    assert_eq!(
        offset_of!(GhosttyStyle, flags),
        12,
        "GhosttyStyle.flags offset"
    );
    assert_eq!(
        offset_of!(GhosttyStyle, reserved),
        14,
        "GhosttyStyle.reserved offset"
    );
    assert_eq!(size_of::<GhosttyStyleColor>(), 4, "GhosttyStyleColor size");
    assert_eq!(
        align_of::<GhosttyStyleColor>(),
        1,
        "GhosttyStyleColor align"
    );
    assert_eq!(
        offset_of!(GhosttyStyleColor, tag),
        0,
        "GhosttyStyleColor.tag offset"
    );
    assert_eq!(
        offset_of!(GhosttyStyleColor, value),
        1,
        "GhosttyStyleColor.value offset"
    );
    assert_eq!(
        size_of::<GhosttySurfacePosition>(),
        16,
        "GhosttySurfacePosition size"
    );
    assert_eq!(
        align_of::<GhosttySurfacePosition>(),
        8,
        "GhosttySurfacePosition align"
    );
    assert_eq!(
        offset_of!(GhosttySurfacePosition, x),
        0,
        "GhosttySurfacePosition.x offset"
    );
    assert_eq!(
        offset_of!(GhosttySurfacePosition, y),
        8,
        "GhosttySurfacePosition.y offset"
    );
    assert_eq!(size_of::<GhosttySysImage>(), 24, "GhosttySysImage size");
    assert_eq!(align_of::<GhosttySysImage>(), 8, "GhosttySysImage align");
    assert_eq!(
        offset_of!(GhosttySysImage, width),
        0,
        "GhosttySysImage.width offset"
    );
    assert_eq!(
        offset_of!(GhosttySysImage, height),
        4,
        "GhosttySysImage.height offset"
    );
    assert_eq!(
        offset_of!(GhosttySysImage, data),
        8,
        "GhosttySysImage.data offset"
    );
    assert_eq!(
        offset_of!(GhosttySysImage, data_len),
        16,
        "GhosttySysImage.data_len offset"
    );
    assert_eq!(
        size_of::<GhosttyTerminalDesktopNotification>(),
        32,
        "GhosttyTerminalDesktopNotification size"
    );
    assert_eq!(
        align_of::<GhosttyTerminalDesktopNotification>(),
        8,
        "GhosttyTerminalDesktopNotification align"
    );
    assert_eq!(
        offset_of!(GhosttyTerminalDesktopNotification, title),
        0,
        "GhosttyTerminalDesktopNotification.title offset"
    );
    assert_eq!(
        offset_of!(GhosttyTerminalDesktopNotification, body),
        16,
        "GhosttyTerminalDesktopNotification.body offset"
    );
    assert_eq!(
        size_of::<GhosttyTerminalMemoryUsage>(),
        112,
        "GhosttyTerminalMemoryUsage size"
    );
    assert_eq!(
        align_of::<GhosttyTerminalMemoryUsage>(),
        8,
        "GhosttyTerminalMemoryUsage align"
    );
    assert_eq!(
        offset_of!(GhosttyTerminalMemoryUsage, size),
        0,
        "GhosttyTerminalMemoryUsage.size offset"
    );
    assert_eq!(
        offset_of!(GhosttyTerminalMemoryUsage, compression_supported),
        8,
        "GhosttyTerminalMemoryUsage.compression_supported offset"
    );
    assert_eq!(
        offset_of!(GhosttyTerminalMemoryUsage, primary_pages),
        16,
        "GhosttyTerminalMemoryUsage.primary_pages offset"
    );
    assert_eq!(
        offset_of!(GhosttyTerminalMemoryUsage, primary_virtual_bytes),
        24,
        "GhosttyTerminalMemoryUsage.primary_virtual_bytes offset"
    );
    assert_eq!(
        offset_of!(GhosttyTerminalMemoryUsage, primary_resident_bytes),
        32,
        "GhosttyTerminalMemoryUsage.primary_resident_bytes offset"
    );
    assert_eq!(
        offset_of!(GhosttyTerminalMemoryUsage, primary_compressed_pages),
        40,
        "GhosttyTerminalMemoryUsage.primary_compressed_pages offset"
    );
    assert_eq!(
        offset_of!(GhosttyTerminalMemoryUsage, primary_compressed_bytes),
        48,
        "GhosttyTerminalMemoryUsage.primary_compressed_bytes offset"
    );
    assert_eq!(
        offset_of!(GhosttyTerminalMemoryUsage, primary_image_bytes),
        56,
        "GhosttyTerminalMemoryUsage.primary_image_bytes offset"
    );
    assert_eq!(
        offset_of!(GhosttyTerminalMemoryUsage, alternate_pages),
        64,
        "GhosttyTerminalMemoryUsage.alternate_pages offset"
    );
    assert_eq!(
        offset_of!(GhosttyTerminalMemoryUsage, alternate_virtual_bytes),
        72,
        "GhosttyTerminalMemoryUsage.alternate_virtual_bytes offset"
    );
    assert_eq!(
        offset_of!(GhosttyTerminalMemoryUsage, alternate_resident_bytes),
        80,
        "GhosttyTerminalMemoryUsage.alternate_resident_bytes offset"
    );
    assert_eq!(
        offset_of!(GhosttyTerminalMemoryUsage, alternate_compressed_pages),
        88,
        "GhosttyTerminalMemoryUsage.alternate_compressed_pages offset"
    );
    assert_eq!(
        offset_of!(GhosttyTerminalMemoryUsage, alternate_compressed_bytes),
        96,
        "GhosttyTerminalMemoryUsage.alternate_compressed_bytes offset"
    );
    assert_eq!(
        offset_of!(GhosttyTerminalMemoryUsage, alternate_image_bytes),
        104,
        "GhosttyTerminalMemoryUsage.alternate_image_bytes offset"
    );
    assert_eq!(
        size_of::<GhosttyTerminalModeConfig>(),
        4,
        "GhosttyTerminalModeConfig size"
    );
    assert_eq!(
        align_of::<GhosttyTerminalModeConfig>(),
        2,
        "GhosttyTerminalModeConfig align"
    );
    assert_eq!(
        offset_of!(GhosttyTerminalModeConfig, mode),
        0,
        "GhosttyTerminalModeConfig.mode offset"
    );
    assert_eq!(
        offset_of!(GhosttyTerminalModeConfig, value),
        2,
        "GhosttyTerminalModeConfig.value offset"
    );
    assert_eq!(
        size_of::<GhosttyTerminalProgramStatus>(),
        80,
        "GhosttyTerminalProgramStatus size"
    );
    assert_eq!(
        align_of::<GhosttyTerminalProgramStatus>(),
        8,
        "GhosttyTerminalProgramStatus align"
    );
    assert_eq!(
        offset_of!(GhosttyTerminalProgramStatus, state),
        0,
        "GhosttyTerminalProgramStatus.state offset"
    );
    assert_eq!(
        offset_of!(GhosttyTerminalProgramStatus, kind),
        4,
        "GhosttyTerminalProgramStatus.kind offset"
    );
    assert_eq!(
        offset_of!(GhosttyTerminalProgramStatus, progress),
        8,
        "GhosttyTerminalProgramStatus.progress offset"
    );
    assert_eq!(
        offset_of!(GhosttyTerminalProgramStatus, id),
        16,
        "GhosttyTerminalProgramStatus.id offset"
    );
    assert_eq!(
        offset_of!(GhosttyTerminalProgramStatus, app),
        32,
        "GhosttyTerminalProgramStatus.app offset"
    );
    assert_eq!(
        offset_of!(GhosttyTerminalProgramStatus, title),
        48,
        "GhosttyTerminalProgramStatus.title offset"
    );
    assert_eq!(
        offset_of!(GhosttyTerminalProgramStatus, message),
        64,
        "GhosttyTerminalProgramStatus.message offset"
    );
    assert_eq!(
        size_of::<GhosttyTerminalProgressReport>(),
        8,
        "GhosttyTerminalProgressReport size"
    );
    assert_eq!(
        align_of::<GhosttyTerminalProgressReport>(),
        4,
        "GhosttyTerminalProgressReport align"
    );
    assert_eq!(
        offset_of!(GhosttyTerminalProgressReport, state),
        0,
        "GhosttyTerminalProgressReport.state offset"
    );
    assert_eq!(
        offset_of!(GhosttyTerminalProgressReport, progress),
        4,
        "GhosttyTerminalProgressReport.progress offset"
    );
    assert_eq!(
        size_of::<GhosttyTerminalResizeWindow>(),
        24,
        "GhosttyTerminalResizeWindow size"
    );
    assert_eq!(
        align_of::<GhosttyTerminalResizeWindow>(),
        8,
        "GhosttyTerminalResizeWindow align"
    );
    assert_eq!(
        offset_of!(GhosttyTerminalResizeWindow, tag),
        0,
        "GhosttyTerminalResizeWindow.tag offset"
    );
    assert_eq!(
        offset_of!(GhosttyTerminalResizeWindow, value),
        8,
        "GhosttyTerminalResizeWindow.value offset"
    );
    assert_eq!(
        size_of::<GhosttyTerminalResizeWindowGrid>(),
        4,
        "GhosttyTerminalResizeWindowGrid size"
    );
    assert_eq!(
        align_of::<GhosttyTerminalResizeWindowGrid>(),
        2,
        "GhosttyTerminalResizeWindowGrid align"
    );
    assert_eq!(
        offset_of!(GhosttyTerminalResizeWindowGrid, rows),
        0,
        "GhosttyTerminalResizeWindowGrid.rows offset"
    );
    assert_eq!(
        offset_of!(GhosttyTerminalResizeWindowGrid, columns),
        2,
        "GhosttyTerminalResizeWindowGrid.columns offset"
    );
    assert_eq!(
        size_of::<GhosttyTerminalScrollViewport>(),
        24,
        "GhosttyTerminalScrollViewport size"
    );
    assert_eq!(
        align_of::<GhosttyTerminalScrollViewport>(),
        8,
        "GhosttyTerminalScrollViewport align"
    );
    assert_eq!(
        offset_of!(GhosttyTerminalScrollViewport, tag),
        0,
        "GhosttyTerminalScrollViewport.tag offset"
    );
    assert_eq!(
        offset_of!(GhosttyTerminalScrollViewport, value),
        8,
        "GhosttyTerminalScrollViewport.value offset"
    );
    assert_eq!(
        size_of::<GhosttyTerminalScrollbar>(),
        24,
        "GhosttyTerminalScrollbar size"
    );
    assert_eq!(
        align_of::<GhosttyTerminalScrollbar>(),
        8,
        "GhosttyTerminalScrollbar align"
    );
    assert_eq!(
        offset_of!(GhosttyTerminalScrollbar, total),
        0,
        "GhosttyTerminalScrollbar.total offset"
    );
    assert_eq!(
        offset_of!(GhosttyTerminalScrollbar, offset),
        8,
        "GhosttyTerminalScrollbar.offset offset"
    );
    assert_eq!(
        offset_of!(GhosttyTerminalScrollbar, len),
        16,
        "GhosttyTerminalScrollbar.len offset"
    );
    assert_eq!(
        size_of::<GhosttyTerminalSelectLineOptions>(),
        48,
        "GhosttyTerminalSelectLineOptions size"
    );
    assert_eq!(
        align_of::<GhosttyTerminalSelectLineOptions>(),
        8,
        "GhosttyTerminalSelectLineOptions align"
    );
    assert_eq!(
        offset_of!(GhosttyTerminalSelectLineOptions, size),
        0,
        "GhosttyTerminalSelectLineOptions.size offset"
    );
    assert_eq!(
        offset_of!(GhosttyTerminalSelectLineOptions, r#ref),
        8,
        "GhosttyTerminalSelectLineOptions.ref offset"
    );
    assert_eq!(
        offset_of!(GhosttyTerminalSelectLineOptions, whitespace),
        24,
        "GhosttyTerminalSelectLineOptions.whitespace offset"
    );
    assert_eq!(
        offset_of!(GhosttyTerminalSelectLineOptions, whitespace_len),
        32,
        "GhosttyTerminalSelectLineOptions.whitespace_len offset"
    );
    assert_eq!(
        offset_of!(GhosttyTerminalSelectLineOptions, semantic_prompt_boundary),
        40,
        "GhosttyTerminalSelectLineOptions.semantic_prompt_boundary offset"
    );
    assert_eq!(
        size_of::<GhosttyTerminalSelectWordBetweenOptions>(),
        56,
        "GhosttyTerminalSelectWordBetweenOptions size"
    );
    assert_eq!(
        align_of::<GhosttyTerminalSelectWordBetweenOptions>(),
        8,
        "GhosttyTerminalSelectWordBetweenOptions align"
    );
    assert_eq!(
        offset_of!(GhosttyTerminalSelectWordBetweenOptions, size),
        0,
        "GhosttyTerminalSelectWordBetweenOptions.size offset"
    );
    assert_eq!(
        offset_of!(GhosttyTerminalSelectWordBetweenOptions, start),
        8,
        "GhosttyTerminalSelectWordBetweenOptions.start offset"
    );
    assert_eq!(
        offset_of!(GhosttyTerminalSelectWordBetweenOptions, end),
        24,
        "GhosttyTerminalSelectWordBetweenOptions.end offset"
    );
    assert_eq!(
        offset_of!(GhosttyTerminalSelectWordBetweenOptions, boundary_codepoints),
        40,
        "GhosttyTerminalSelectWordBetweenOptions.boundary_codepoints offset"
    );
    assert_eq!(
        offset_of!(
            GhosttyTerminalSelectWordBetweenOptions,
            boundary_codepoints_len
        ),
        48,
        "GhosttyTerminalSelectWordBetweenOptions.boundary_codepoints_len offset"
    );
    assert_eq!(
        size_of::<GhosttyTerminalSelectWordOptions>(),
        40,
        "GhosttyTerminalSelectWordOptions size"
    );
    assert_eq!(
        align_of::<GhosttyTerminalSelectWordOptions>(),
        8,
        "GhosttyTerminalSelectWordOptions align"
    );
    assert_eq!(
        offset_of!(GhosttyTerminalSelectWordOptions, size),
        0,
        "GhosttyTerminalSelectWordOptions.size offset"
    );
    assert_eq!(
        offset_of!(GhosttyTerminalSelectWordOptions, r#ref),
        8,
        "GhosttyTerminalSelectWordOptions.ref offset"
    );
    assert_eq!(
        offset_of!(GhosttyTerminalSelectWordOptions, boundary_codepoints),
        24,
        "GhosttyTerminalSelectWordOptions.boundary_codepoints offset"
    );
    assert_eq!(
        offset_of!(GhosttyTerminalSelectWordOptions, boundary_codepoints_len),
        32,
        "GhosttyTerminalSelectWordOptions.boundary_codepoints_len offset"
    );
    assert_eq!(
        size_of::<GhosttyTerminalSemanticPrompt>(),
        48,
        "GhosttyTerminalSemanticPrompt size"
    );
    assert_eq!(
        align_of::<GhosttyTerminalSemanticPrompt>(),
        8,
        "GhosttyTerminalSemanticPrompt align"
    );
    assert_eq!(
        offset_of!(GhosttyTerminalSemanticPrompt, kind),
        0,
        "GhosttyTerminalSemanticPrompt.kind offset"
    );
    assert_eq!(
        offset_of!(GhosttyTerminalSemanticPrompt, prompt_kind),
        4,
        "GhosttyTerminalSemanticPrompt.prompt_kind offset"
    );
    assert_eq!(
        offset_of!(GhosttyTerminalSemanticPrompt, has_exit_code),
        8,
        "GhosttyTerminalSemanticPrompt.has_exit_code offset"
    );
    assert_eq!(
        offset_of!(GhosttyTerminalSemanticPrompt, exit_code),
        12,
        "GhosttyTerminalSemanticPrompt.exit_code offset"
    );
    assert_eq!(
        offset_of!(GhosttyTerminalSemanticPrompt, command),
        16,
        "GhosttyTerminalSemanticPrompt.command offset"
    );
    assert_eq!(
        offset_of!(GhosttyTerminalSemanticPrompt, error),
        32,
        "GhosttyTerminalSemanticPrompt.error offset"
    );
    assert_eq!(
        size_of::<GhosttyTerminalUnknownOscSequence>(),
        32,
        "GhosttyTerminalUnknownOscSequence size"
    );
    assert_eq!(
        align_of::<GhosttyTerminalUnknownOscSequence>(),
        8,
        "GhosttyTerminalUnknownOscSequence align"
    );
    assert_eq!(
        offset_of!(GhosttyTerminalUnknownOscSequence, truncated),
        0,
        "GhosttyTerminalUnknownOscSequence.truncated offset"
    );
    assert_eq!(
        offset_of!(GhosttyTerminalUnknownOscSequence, content),
        8,
        "GhosttyTerminalUnknownOscSequence.content offset"
    );
    assert_eq!(
        offset_of!(GhosttyTerminalUnknownOscSequence, terminator),
        24,
        "GhosttyTerminalUnknownOscSequence.terminator offset"
    );
    assert_eq!(
        size_of::<GhosttyTerminalUnknownSequence>(),
        136,
        "GhosttyTerminalUnknownSequence size"
    );
    assert_eq!(
        align_of::<GhosttyTerminalUnknownSequence>(),
        8,
        "GhosttyTerminalUnknownSequence align"
    );
    assert_eq!(
        offset_of!(GhosttyTerminalUnknownSequence, tag),
        0,
        "GhosttyTerminalUnknownSequence.tag offset"
    );
    assert_eq!(
        offset_of!(GhosttyTerminalUnknownSequence, value),
        8,
        "GhosttyTerminalUnknownSequence.value offset"
    );
    assert_eq!(
        size_of::<GhosttyTerminalUnknownStringSequence>(),
        24,
        "GhosttyTerminalUnknownStringSequence size"
    );
    assert_eq!(
        align_of::<GhosttyTerminalUnknownStringSequence>(),
        8,
        "GhosttyTerminalUnknownStringSequence align"
    );
    assert_eq!(
        offset_of!(GhosttyTerminalUnknownStringSequence, truncated),
        0,
        "GhosttyTerminalUnknownStringSequence.truncated offset"
    );
    assert_eq!(
        offset_of!(GhosttyTerminalUnknownStringSequence, content),
        8,
        "GhosttyTerminalUnknownStringSequence.content offset"
    );
    assert_eq!(
        size_of::<GhosttyTerminalWriteStop>(),
        40,
        "GhosttyTerminalWriteStop size"
    );
    assert_eq!(
        align_of::<GhosttyTerminalWriteStop>(),
        8,
        "GhosttyTerminalWriteStop align"
    );
    assert_eq!(
        offset_of!(GhosttyTerminalWriteStop, size),
        0,
        "GhosttyTerminalWriteStop.size offset"
    );
    assert_eq!(
        offset_of!(GhosttyTerminalWriteStop, consumed),
        8,
        "GhosttyTerminalWriteStop.consumed offset"
    );
    assert_eq!(
        offset_of!(GhosttyTerminalWriteStop, reached),
        16,
        "GhosttyTerminalWriteStop.reached offset"
    );
    assert_eq!(
        offset_of!(GhosttyTerminalWriteStop, kind),
        20,
        "GhosttyTerminalWriteStop.kind offset"
    );
    assert_eq!(
        offset_of!(GhosttyTerminalWriteStop, introducer),
        24,
        "GhosttyTerminalWriteStop.introducer offset"
    );
    assert_eq!(
        offset_of!(GhosttyTerminalWriteStop, end),
        28,
        "GhosttyTerminalWriteStop.end offset"
    );
    assert_eq!(
        offset_of!(GhosttyTerminalWriteStop, byte),
        32,
        "GhosttyTerminalWriteStop.byte offset"
    );
    assert_eq!(size_of::<GhosttyWriter>(), 16, "GhosttyWriter size");
    assert_eq!(align_of::<GhosttyWriter>(), 8, "GhosttyWriter align");
    assert_eq!(
        offset_of!(GhosttyWriter, write),
        0,
        "GhosttyWriter.write offset"
    );
    assert_eq!(
        offset_of!(GhosttyWriter, userdata),
        8,
        "GhosttyWriter.userdata offset"
    );
}

#[test]
fn verify_all_union_layouts() {
    assert_eq!(size_of::<GhosttyPointValue>(), 16, "GhosttyPointValue size");
    assert_eq!(
        align_of::<GhosttyPointValue>(),
        8,
        "GhosttyPointValue align"
    );
    assert_eq!(
        size_of::<GhosttySgrAttributeValue>(),
        64,
        "GhosttySgrAttributeValue size"
    );
    assert_eq!(
        align_of::<GhosttySgrAttributeValue>(),
        8,
        "GhosttySgrAttributeValue align"
    );
    assert_eq!(
        size_of::<GhosttyStyleColorValue>(),
        3,
        "GhosttyStyleColorValue size"
    );
    assert_eq!(
        align_of::<GhosttyStyleColorValue>(),
        1,
        "GhosttyStyleColorValue align"
    );
    assert_eq!(
        size_of::<GhosttyTerminalResizeWindowValue>(),
        16,
        "GhosttyTerminalResizeWindowValue size"
    );
    assert_eq!(
        align_of::<GhosttyTerminalResizeWindowValue>(),
        8,
        "GhosttyTerminalResizeWindowValue align"
    );
    assert_eq!(
        size_of::<GhosttyTerminalScrollViewportValue>(),
        16,
        "GhosttyTerminalScrollViewportValue size"
    );
    assert_eq!(
        align_of::<GhosttyTerminalScrollViewportValue>(),
        8,
        "GhosttyTerminalScrollViewportValue align"
    );
    assert_eq!(
        size_of::<GhosttyTerminalUnknownSequenceValue>(),
        128,
        "GhosttyTerminalUnknownSequenceValue size"
    );
    assert_eq!(
        align_of::<GhosttyTerminalUnknownSequenceValue>(),
        8,
        "GhosttyTerminalUnknownSequenceValue align"
    );
}

#[test]
fn verify_all_enum_alias_opaque_packed_layouts() {
    assert_eq!(
        size_of::<GhosttyAllocatorAllocFn>(),
        8,
        "GhosttyAllocatorAllocFn size"
    );
    assert_eq!(
        align_of::<GhosttyAllocatorAllocFn>(),
        8,
        "GhosttyAllocatorAllocFn align"
    );
    assert_eq!(
        size_of::<GhosttyAllocatorFreeFn>(),
        8,
        "GhosttyAllocatorFreeFn size"
    );
    assert_eq!(
        align_of::<GhosttyAllocatorFreeFn>(),
        8,
        "GhosttyAllocatorFreeFn align"
    );
    assert_eq!(
        size_of::<GhosttyAllocatorRemapFn>(),
        8,
        "GhosttyAllocatorRemapFn size"
    );
    assert_eq!(
        align_of::<GhosttyAllocatorRemapFn>(),
        8,
        "GhosttyAllocatorRemapFn align"
    );
    assert_eq!(
        size_of::<GhosttyAllocatorResizeFn>(),
        8,
        "GhosttyAllocatorResizeFn size"
    );
    assert_eq!(
        align_of::<GhosttyAllocatorResizeFn>(),
        8,
        "GhosttyAllocatorResizeFn align"
    );
    assert_eq!(size_of::<GhosttyBuildInfo>(), 4, "GhosttyBuildInfo size");
    assert_eq!(align_of::<GhosttyBuildInfo>(), 4, "GhosttyBuildInfo align");
    assert_eq!(size_of::<GhosttyCell>(), 8, "GhosttyCell size");
    assert_eq!(align_of::<GhosttyCell>(), 8, "GhosttyCell align");
    assert_eq!(
        size_of::<GhosttyCellContentTag>(),
        4,
        "GhosttyCellContentTag size"
    );
    assert_eq!(
        align_of::<GhosttyCellContentTag>(),
        4,
        "GhosttyCellContentTag align"
    );
    assert_eq!(size_of::<GhosttyCellData>(), 4, "GhosttyCellData size");
    assert_eq!(align_of::<GhosttyCellData>(), 4, "GhosttyCellData align");
    assert_eq!(
        size_of::<GhosttyCellSemanticContent>(),
        4,
        "GhosttyCellSemanticContent size"
    );
    assert_eq!(
        align_of::<GhosttyCellSemanticContent>(),
        4,
        "GhosttyCellSemanticContent align"
    );
    assert_eq!(size_of::<GhosttyCellWide>(), 4, "GhosttyCellWide size");
    assert_eq!(align_of::<GhosttyCellWide>(), 4, "GhosttyCellWide align");
    assert_eq!(
        size_of::<GhosttyClipboardLocation>(),
        4,
        "GhosttyClipboardLocation size"
    );
    assert_eq!(
        align_of::<GhosttyClipboardLocation>(),
        4,
        "GhosttyClipboardLocation align"
    );
    assert_eq!(
        size_of::<GhosttyClipboardReadReplyFn>(),
        8,
        "GhosttyClipboardReadReplyFn size"
    );
    assert_eq!(
        align_of::<GhosttyClipboardReadReplyFn>(),
        8,
        "GhosttyClipboardReadReplyFn align"
    );
    assert_eq!(
        size_of::<GhosttyClipboardReadResult>(),
        4,
        "GhosttyClipboardReadResult size"
    );
    assert_eq!(
        align_of::<GhosttyClipboardReadResult>(),
        4,
        "GhosttyClipboardReadResult align"
    );
    assert_eq!(
        size_of::<GhosttyClipboardWriteReplyFn>(),
        8,
        "GhosttyClipboardWriteReplyFn size"
    );
    assert_eq!(
        align_of::<GhosttyClipboardWriteReplyFn>(),
        8,
        "GhosttyClipboardWriteReplyFn align"
    );
    assert_eq!(
        size_of::<GhosttyClipboardWriteResult>(),
        4,
        "GhosttyClipboardWriteResult size"
    );
    assert_eq!(
        align_of::<GhosttyClipboardWriteResult>(),
        4,
        "GhosttyClipboardWriteResult align"
    );
    assert_eq!(
        size_of::<GhosttyColorPaletteIndex>(),
        1,
        "GhosttyColorPaletteIndex size"
    );
    assert_eq!(
        align_of::<GhosttyColorPaletteIndex>(),
        1,
        "GhosttyColorPaletteIndex align"
    );
    assert_eq!(
        size_of::<GhosttyColorScheme>(),
        4,
        "GhosttyColorScheme size"
    );
    assert_eq!(
        align_of::<GhosttyColorScheme>(),
        4,
        "GhosttyColorScheme align"
    );
    assert_eq!(
        size_of::<GhosttyCursorStyle>(),
        4,
        "GhosttyCursorStyle size"
    );
    assert_eq!(
        align_of::<GhosttyCursorStyle>(),
        4,
        "GhosttyCursorStyle align"
    );
    assert_eq!(size_of::<GhosttyFocusEvent>(), 4, "GhosttyFocusEvent size");
    assert_eq!(
        align_of::<GhosttyFocusEvent>(),
        4,
        "GhosttyFocusEvent align"
    );
    assert_eq!(size_of::<GhosttyFormatter>(), 8, "GhosttyFormatter size");
    assert_eq!(align_of::<GhosttyFormatter>(), 8, "GhosttyFormatter align");
    assert_eq!(
        size_of::<GhosttyFormatterExtras>(),
        4,
        "GhosttyFormatterExtras size"
    );
    assert_eq!(
        align_of::<GhosttyFormatterExtras>(),
        4,
        "GhosttyFormatterExtras align"
    );
    assert_eq!(
        size_of::<GhosttyFormatterFormat>(),
        4,
        "GhosttyFormatterFormat size"
    );
    assert_eq!(
        align_of::<GhosttyFormatterFormat>(),
        4,
        "GhosttyFormatterFormat align"
    );
    assert_eq!(
        size_of::<GhosttyFormatterOption>(),
        4,
        "GhosttyFormatterOption size"
    );
    assert_eq!(
        align_of::<GhosttyFormatterOption>(),
        4,
        "GhosttyFormatterOption align"
    );
    assert_eq!(size_of::<GhosttyImageLayer>(), 4, "GhosttyImageLayer size");
    assert_eq!(
        align_of::<GhosttyImageLayer>(),
        4,
        "GhosttyImageLayer align"
    );
    assert_eq!(
        size_of::<GhosttyImageProtocol>(),
        4,
        "GhosttyImageProtocol size"
    );
    assert_eq!(
        align_of::<GhosttyImageProtocol>(),
        4,
        "GhosttyImageProtocol align"
    );
    assert_eq!(size_of::<GhosttyKey>(), 4, "GhosttyKey size");
    assert_eq!(align_of::<GhosttyKey>(), 4, "GhosttyKey align");
    assert_eq!(size_of::<GhosttyKeyAction>(), 4, "GhosttyKeyAction size");
    assert_eq!(align_of::<GhosttyKeyAction>(), 4, "GhosttyKeyAction align");
    assert_eq!(size_of::<GhosttyKeyEncoder>(), 8, "GhosttyKeyEncoder size");
    assert_eq!(
        align_of::<GhosttyKeyEncoder>(),
        8,
        "GhosttyKeyEncoder align"
    );
    assert_eq!(
        size_of::<GhosttyKeyEncoderOption>(),
        4,
        "GhosttyKeyEncoderOption size"
    );
    assert_eq!(
        align_of::<GhosttyKeyEncoderOption>(),
        4,
        "GhosttyKeyEncoderOption align"
    );
    assert_eq!(size_of::<GhosttyKeyEvent>(), 8, "GhosttyKeyEvent size");
    assert_eq!(align_of::<GhosttyKeyEvent>(), 8, "GhosttyKeyEvent align");
    assert_eq!(
        size_of::<GhosttyKittyGraphics>(),
        8,
        "GhosttyKittyGraphics size"
    );
    assert_eq!(
        align_of::<GhosttyKittyGraphics>(),
        8,
        "GhosttyKittyGraphics align"
    );
    assert_eq!(
        size_of::<GhosttyKittyGraphicsData>(),
        4,
        "GhosttyKittyGraphicsData size"
    );
    assert_eq!(
        align_of::<GhosttyKittyGraphicsData>(),
        4,
        "GhosttyKittyGraphicsData align"
    );
    assert_eq!(
        size_of::<GhosttyKittyGraphicsImage>(),
        8,
        "GhosttyKittyGraphicsImage size"
    );
    assert_eq!(
        align_of::<GhosttyKittyGraphicsImage>(),
        8,
        "GhosttyKittyGraphicsImage align"
    );
    assert_eq!(
        size_of::<GhosttyKittyGraphicsImageData>(),
        4,
        "GhosttyKittyGraphicsImageData size"
    );
    assert_eq!(
        align_of::<GhosttyKittyGraphicsImageData>(),
        4,
        "GhosttyKittyGraphicsImageData align"
    );
    assert_eq!(
        size_of::<GhosttyKittyGraphicsPlacementData>(),
        4,
        "GhosttyKittyGraphicsPlacementData size"
    );
    assert_eq!(
        align_of::<GhosttyKittyGraphicsPlacementData>(),
        4,
        "GhosttyKittyGraphicsPlacementData align"
    );
    assert_eq!(
        size_of::<GhosttyKittyGraphicsPlacementIterator>(),
        8,
        "GhosttyKittyGraphicsPlacementIterator size"
    );
    assert_eq!(
        align_of::<GhosttyKittyGraphicsPlacementIterator>(),
        8,
        "GhosttyKittyGraphicsPlacementIterator align"
    );
    assert_eq!(
        size_of::<GhosttyKittyGraphicsPlacementIteratorOption>(),
        4,
        "GhosttyKittyGraphicsPlacementIteratorOption size"
    );
    assert_eq!(
        align_of::<GhosttyKittyGraphicsPlacementIteratorOption>(),
        4,
        "GhosttyKittyGraphicsPlacementIteratorOption align"
    );
    assert_eq!(
        size_of::<GhosttyKittyImageCompression>(),
        4,
        "GhosttyKittyImageCompression size"
    );
    assert_eq!(
        align_of::<GhosttyKittyImageCompression>(),
        4,
        "GhosttyKittyImageCompression align"
    );
    assert_eq!(
        size_of::<GhosttyKittyImageFormat>(),
        4,
        "GhosttyKittyImageFormat size"
    );
    assert_eq!(
        align_of::<GhosttyKittyImageFormat>(),
        4,
        "GhosttyKittyImageFormat align"
    );
    assert_eq!(
        size_of::<GhosttyKittyKeyFlags>(),
        1,
        "GhosttyKittyKeyFlags size"
    );
    assert_eq!(
        align_of::<GhosttyKittyKeyFlags>(),
        1,
        "GhosttyKittyKeyFlags align"
    );
    assert_eq!(
        size_of::<GhosttyMimeReaderFn>(),
        8,
        "GhosttyMimeReaderFn size"
    );
    assert_eq!(
        align_of::<GhosttyMimeReaderFn>(),
        8,
        "GhosttyMimeReaderFn align"
    );
    assert_eq!(size_of::<GhosttyMode>(), 2, "GhosttyMode size");
    assert_eq!(align_of::<GhosttyMode>(), 2, "GhosttyMode align");
    assert_eq!(
        size_of::<GhosttyModeReportState>(),
        4,
        "GhosttyModeReportState size"
    );
    assert_eq!(
        align_of::<GhosttyModeReportState>(),
        4,
        "GhosttyModeReportState align"
    );
    assert_eq!(size_of::<GhosttyMods>(), 2, "GhosttyMods size");
    assert_eq!(align_of::<GhosttyMods>(), 2, "GhosttyMods align");
    assert_eq!(
        size_of::<GhosttyMouseAction>(),
        4,
        "GhosttyMouseAction size"
    );
    assert_eq!(
        align_of::<GhosttyMouseAction>(),
        4,
        "GhosttyMouseAction align"
    );
    assert_eq!(
        size_of::<GhosttyMouseButton>(),
        4,
        "GhosttyMouseButton size"
    );
    assert_eq!(
        align_of::<GhosttyMouseButton>(),
        4,
        "GhosttyMouseButton align"
    );
    assert_eq!(
        size_of::<GhosttyMouseEncoder>(),
        8,
        "GhosttyMouseEncoder size"
    );
    assert_eq!(
        align_of::<GhosttyMouseEncoder>(),
        8,
        "GhosttyMouseEncoder align"
    );
    assert_eq!(
        size_of::<GhosttyMouseEncoderOption>(),
        4,
        "GhosttyMouseEncoderOption size"
    );
    assert_eq!(
        align_of::<GhosttyMouseEncoderOption>(),
        4,
        "GhosttyMouseEncoderOption align"
    );
    assert_eq!(size_of::<GhosttyMouseEvent>(), 8, "GhosttyMouseEvent size");
    assert_eq!(
        align_of::<GhosttyMouseEvent>(),
        8,
        "GhosttyMouseEvent align"
    );
    assert_eq!(
        size_of::<GhosttyMouseFormat>(),
        4,
        "GhosttyMouseFormat size"
    );
    assert_eq!(
        align_of::<GhosttyMouseFormat>(),
        4,
        "GhosttyMouseFormat align"
    );
    assert_eq!(size_of::<GhosttyMouseShape>(), 4, "GhosttyMouseShape size");
    assert_eq!(
        align_of::<GhosttyMouseShape>(),
        4,
        "GhosttyMouseShape align"
    );
    assert_eq!(
        size_of::<GhosttyMouseTrackingMode>(),
        4,
        "GhosttyMouseTrackingMode size"
    );
    assert_eq!(
        align_of::<GhosttyMouseTrackingMode>(),
        4,
        "GhosttyMouseTrackingMode align"
    );
    assert_eq!(
        size_of::<GhosttyOptimizeMode>(),
        4,
        "GhosttyOptimizeMode size"
    );
    assert_eq!(
        align_of::<GhosttyOptimizeMode>(),
        4,
        "GhosttyOptimizeMode align"
    );
    assert_eq!(
        size_of::<GhosttyOptionAsAlt>(),
        4,
        "GhosttyOptionAsAlt size"
    );
    assert_eq!(
        align_of::<GhosttyOptionAsAlt>(),
        4,
        "GhosttyOptionAsAlt align"
    );
    assert_eq!(size_of::<GhosttyOscCommand>(), 8, "GhosttyOscCommand size");
    assert_eq!(
        align_of::<GhosttyOscCommand>(),
        8,
        "GhosttyOscCommand align"
    );
    assert_eq!(
        size_of::<GhosttyOscCommandData>(),
        4,
        "GhosttyOscCommandData size"
    );
    assert_eq!(
        align_of::<GhosttyOscCommandData>(),
        4,
        "GhosttyOscCommandData align"
    );
    assert_eq!(
        size_of::<GhosttyOscCommandType>(),
        4,
        "GhosttyOscCommandType size"
    );
    assert_eq!(
        align_of::<GhosttyOscCommandType>(),
        4,
        "GhosttyOscCommandType align"
    );
    assert_eq!(size_of::<GhosttyOscOption>(), 4, "GhosttyOscOption size");
    assert_eq!(align_of::<GhosttyOscOption>(), 4, "GhosttyOscOption align");
    assert_eq!(size_of::<GhosttyOscParser>(), 8, "GhosttyOscParser size");
    assert_eq!(align_of::<GhosttyOscParser>(), 8, "GhosttyOscParser align");
    assert_eq!(
        size_of::<GhosttyOscTerminator>(),
        4,
        "GhosttyOscTerminator size"
    );
    assert_eq!(
        align_of::<GhosttyOscTerminator>(),
        4,
        "GhosttyOscTerminator align"
    );
    assert_eq!(
        size_of::<GhosttyPasteSource>(),
        4,
        "GhosttyPasteSource size"
    );
    assert_eq!(
        align_of::<GhosttyPasteSource>(),
        4,
        "GhosttyPasteSource align"
    );
    assert_eq!(size_of::<GhosttyPointTag>(), 4, "GhosttyPointTag size");
    assert_eq!(align_of::<GhosttyPointTag>(), 4, "GhosttyPointTag align");
    assert_eq!(
        size_of::<GhosttyProgramStatusKind>(),
        4,
        "GhosttyProgramStatusKind size"
    );
    assert_eq!(
        align_of::<GhosttyProgramStatusKind>(),
        4,
        "GhosttyProgramStatusKind align"
    );
    assert_eq!(
        size_of::<GhosttyProgramStatusState>(),
        4,
        "GhosttyProgramStatusState size"
    );
    assert_eq!(
        align_of::<GhosttyProgramStatusState>(),
        4,
        "GhosttyProgramStatusState align"
    );
    assert_eq!(size_of::<GhosttyReaderFn>(), 8, "GhosttyReaderFn size");
    assert_eq!(align_of::<GhosttyReaderFn>(), 8, "GhosttyReaderFn align");
    assert_eq!(
        size_of::<GhosttyRenderState>(),
        8,
        "GhosttyRenderState size"
    );
    assert_eq!(
        align_of::<GhosttyRenderState>(),
        8,
        "GhosttyRenderState align"
    );
    assert_eq!(
        size_of::<GhosttyRenderStateData>(),
        4,
        "GhosttyRenderStateData size"
    );
    assert_eq!(
        align_of::<GhosttyRenderStateData>(),
        4,
        "GhosttyRenderStateData align"
    );
    assert_eq!(
        size_of::<GhosttyRenderStateDirty>(),
        4,
        "GhosttyRenderStateDirty size"
    );
    assert_eq!(
        align_of::<GhosttyRenderStateDirty>(),
        4,
        "GhosttyRenderStateDirty align"
    );
    assert_eq!(
        size_of::<GhosttyRenderStateImageData>(),
        4,
        "GhosttyRenderStateImageData size"
    );
    assert_eq!(
        align_of::<GhosttyRenderStateImageData>(),
        4,
        "GhosttyRenderStateImageData align"
    );
    assert_eq!(
        size_of::<GhosttyRenderStateImageIterator>(),
        8,
        "GhosttyRenderStateImageIterator size"
    );
    assert_eq!(
        align_of::<GhosttyRenderStateImageIterator>(),
        8,
        "GhosttyRenderStateImageIterator align"
    );
    assert_eq!(
        size_of::<GhosttyRenderStateKittyPlacementKind>(),
        4,
        "GhosttyRenderStateKittyPlacementKind size"
    );
    assert_eq!(
        align_of::<GhosttyRenderStateKittyPlacementKind>(),
        4,
        "GhosttyRenderStateKittyPlacementKind align"
    );
    assert_eq!(
        size_of::<GhosttyRenderStateOption>(),
        4,
        "GhosttyRenderStateOption size"
    );
    assert_eq!(
        align_of::<GhosttyRenderStateOption>(),
        4,
        "GhosttyRenderStateOption align"
    );
    assert_eq!(
        size_of::<GhosttyRenderStateRowCells>(),
        8,
        "GhosttyRenderStateRowCells size"
    );
    assert_eq!(
        align_of::<GhosttyRenderStateRowCells>(),
        8,
        "GhosttyRenderStateRowCells align"
    );
    assert_eq!(
        size_of::<GhosttyRenderStateRowCellsData>(),
        4,
        "GhosttyRenderStateRowCellsData size"
    );
    assert_eq!(
        align_of::<GhosttyRenderStateRowCellsData>(),
        4,
        "GhosttyRenderStateRowCellsData align"
    );
    assert_eq!(
        size_of::<GhosttyRenderStateRowData>(),
        4,
        "GhosttyRenderStateRowData size"
    );
    assert_eq!(
        align_of::<GhosttyRenderStateRowData>(),
        4,
        "GhosttyRenderStateRowData align"
    );
    assert_eq!(
        size_of::<GhosttyRenderStateRowIterator>(),
        8,
        "GhosttyRenderStateRowIterator size"
    );
    assert_eq!(
        align_of::<GhosttyRenderStateRowIterator>(),
        8,
        "GhosttyRenderStateRowIterator align"
    );
    assert_eq!(
        size_of::<GhosttyRenderStateRowOption>(),
        4,
        "GhosttyRenderStateRowOption size"
    );
    assert_eq!(
        align_of::<GhosttyRenderStateRowOption>(),
        4,
        "GhosttyRenderStateRowOption align"
    );
    assert_eq!(size_of::<GhosttyResult>(), 4, "GhosttyResult size");
    assert_eq!(align_of::<GhosttyResult>(), 4, "GhosttyResult align");
    assert_eq!(size_of::<GhosttyRow>(), 8, "GhosttyRow size");
    assert_eq!(align_of::<GhosttyRow>(), 8, "GhosttyRow align");
    assert_eq!(size_of::<GhosttyRowData>(), 4, "GhosttyRowData size");
    assert_eq!(align_of::<GhosttyRowData>(), 4, "GhosttyRowData align");
    assert_eq!(
        size_of::<GhosttyRowSemanticPrompt>(),
        4,
        "GhosttyRowSemanticPrompt size"
    );
    assert_eq!(
        align_of::<GhosttyRowSemanticPrompt>(),
        4,
        "GhosttyRowSemanticPrompt align"
    );
    assert_eq!(size_of::<GhosttySearch>(), 8, "GhosttySearch size");
    assert_eq!(align_of::<GhosttySearch>(), 8, "GhosttySearch align");
    assert_eq!(size_of::<GhosttySearchData>(), 4, "GhosttySearchData size");
    assert_eq!(
        align_of::<GhosttySearchData>(),
        4,
        "GhosttySearchData align"
    );
    assert_eq!(
        size_of::<GhosttySearchOption>(),
        4,
        "GhosttySearchOption size"
    );
    assert_eq!(
        align_of::<GhosttySearchOption>(),
        4,
        "GhosttySearchOption align"
    );
    assert_eq!(
        size_of::<GhosttySearchScroll>(),
        4,
        "GhosttySearchScroll size"
    );
    assert_eq!(
        align_of::<GhosttySearchScroll>(),
        4,
        "GhosttySearchScroll align"
    );
    assert_eq!(
        size_of::<GhosttySearchStatus>(),
        4,
        "GhosttySearchStatus size"
    );
    assert_eq!(
        align_of::<GhosttySearchStatus>(),
        4,
        "GhosttySearchStatus align"
    );
    assert_eq!(
        size_of::<GhosttySelectionAdjust>(),
        4,
        "GhosttySelectionAdjust size"
    );
    assert_eq!(
        align_of::<GhosttySelectionAdjust>(),
        4,
        "GhosttySelectionAdjust align"
    );
    assert_eq!(
        size_of::<GhosttySelectionGesture>(),
        8,
        "GhosttySelectionGesture size"
    );
    assert_eq!(
        align_of::<GhosttySelectionGesture>(),
        8,
        "GhosttySelectionGesture align"
    );
    assert_eq!(
        size_of::<GhosttySelectionGestureAutoscroll>(),
        4,
        "GhosttySelectionGestureAutoscroll size"
    );
    assert_eq!(
        align_of::<GhosttySelectionGestureAutoscroll>(),
        4,
        "GhosttySelectionGestureAutoscroll align"
    );
    assert_eq!(
        size_of::<GhosttySelectionGestureBehavior>(),
        4,
        "GhosttySelectionGestureBehavior size"
    );
    assert_eq!(
        align_of::<GhosttySelectionGestureBehavior>(),
        4,
        "GhosttySelectionGestureBehavior align"
    );
    assert_eq!(
        size_of::<GhosttySelectionGestureData>(),
        4,
        "GhosttySelectionGestureData size"
    );
    assert_eq!(
        align_of::<GhosttySelectionGestureData>(),
        4,
        "GhosttySelectionGestureData align"
    );
    assert_eq!(
        size_of::<GhosttySelectionGestureEvent>(),
        8,
        "GhosttySelectionGestureEvent size"
    );
    assert_eq!(
        align_of::<GhosttySelectionGestureEvent>(),
        8,
        "GhosttySelectionGestureEvent align"
    );
    assert_eq!(
        size_of::<GhosttySelectionGestureEventOption>(),
        4,
        "GhosttySelectionGestureEventOption size"
    );
    assert_eq!(
        align_of::<GhosttySelectionGestureEventOption>(),
        4,
        "GhosttySelectionGestureEventOption align"
    );
    assert_eq!(
        size_of::<GhosttySelectionGestureEventType>(),
        4,
        "GhosttySelectionGestureEventType size"
    );
    assert_eq!(
        align_of::<GhosttySelectionGestureEventType>(),
        4,
        "GhosttySelectionGestureEventType align"
    );
    assert_eq!(
        size_of::<GhosttySelectionOrder>(),
        4,
        "GhosttySelectionOrder size"
    );
    assert_eq!(
        align_of::<GhosttySelectionOrder>(),
        4,
        "GhosttySelectionOrder align"
    );
    assert_eq!(
        size_of::<GhosttySemanticPromptKind>(),
        4,
        "GhosttySemanticPromptKind size"
    );
    assert_eq!(
        align_of::<GhosttySemanticPromptKind>(),
        4,
        "GhosttySemanticPromptKind align"
    );
    assert_eq!(
        size_of::<GhosttySemanticPromptPromptKind>(),
        4,
        "GhosttySemanticPromptPromptKind size"
    );
    assert_eq!(
        align_of::<GhosttySemanticPromptPromptKind>(),
        4,
        "GhosttySemanticPromptPromptKind align"
    );
    assert_eq!(
        size_of::<GhosttySgrAttributeTag>(),
        4,
        "GhosttySgrAttributeTag size"
    );
    assert_eq!(
        align_of::<GhosttySgrAttributeTag>(),
        4,
        "GhosttySgrAttributeTag align"
    );
    assert_eq!(size_of::<GhosttySgrParser>(), 8, "GhosttySgrParser size");
    assert_eq!(align_of::<GhosttySgrParser>(), 8, "GhosttySgrParser align");
    assert_eq!(
        size_of::<GhosttySgrUnderline>(),
        4,
        "GhosttySgrUnderline size"
    );
    assert_eq!(
        align_of::<GhosttySgrUnderline>(),
        4,
        "GhosttySgrUnderline align"
    );
    assert_eq!(
        size_of::<GhosttySizeReportStyle>(),
        4,
        "GhosttySizeReportStyle size"
    );
    assert_eq!(
        align_of::<GhosttySizeReportStyle>(),
        4,
        "GhosttySizeReportStyle align"
    );
    assert_eq!(
        size_of::<GhosttySnapshotDecoder>(),
        8,
        "GhosttySnapshotDecoder size"
    );
    assert_eq!(
        align_of::<GhosttySnapshotDecoder>(),
        8,
        "GhosttySnapshotDecoder align"
    );
    assert_eq!(
        size_of::<GhosttySnapshotDecoderData>(),
        4,
        "GhosttySnapshotDecoderData size"
    );
    assert_eq!(
        align_of::<GhosttySnapshotDecoderData>(),
        4,
        "GhosttySnapshotDecoderData align"
    );
    assert_eq!(
        size_of::<GhosttySnapshotDecoderOption>(),
        4,
        "GhosttySnapshotDecoderOption size"
    );
    assert_eq!(
        align_of::<GhosttySnapshotDecoderOption>(),
        4,
        "GhosttySnapshotDecoderOption align"
    );
    assert_eq!(
        size_of::<GhosttySnapshotDecoderProgressKind>(),
        4,
        "GhosttySnapshotDecoderProgressKind size"
    );
    assert_eq!(
        align_of::<GhosttySnapshotDecoderProgressKind>(),
        4,
        "GhosttySnapshotDecoderProgressKind align"
    );
    assert_eq!(
        size_of::<GhosttyStyleColorTag>(),
        4,
        "GhosttyStyleColorTag size"
    );
    assert_eq!(
        align_of::<GhosttyStyleColorTag>(),
        4,
        "GhosttyStyleColorTag align"
    );
    assert_eq!(size_of::<GhosttyStyleFlags>(), 2, "GhosttyStyleFlags size");
    assert_eq!(
        align_of::<GhosttyStyleFlags>(),
        2,
        "GhosttyStyleFlags align"
    );
    assert_eq!(size_of::<GhosttyStyleId>(), 2, "GhosttyStyleId size");
    assert_eq!(align_of::<GhosttyStyleId>(), 2, "GhosttyStyleId align");
    assert_eq!(
        size_of::<GhosttySysDecodePngFn>(),
        8,
        "GhosttySysDecodePngFn size"
    );
    assert_eq!(
        align_of::<GhosttySysDecodePngFn>(),
        8,
        "GhosttySysDecodePngFn align"
    );
    assert_eq!(size_of::<GhosttySysLogFn>(), 8, "GhosttySysLogFn size");
    assert_eq!(align_of::<GhosttySysLogFn>(), 8, "GhosttySysLogFn align");
    assert_eq!(
        size_of::<GhosttySysLogLevel>(),
        4,
        "GhosttySysLogLevel size"
    );
    assert_eq!(
        align_of::<GhosttySysLogLevel>(),
        4,
        "GhosttySysLogLevel align"
    );
    assert_eq!(size_of::<GhosttySysOption>(), 4, "GhosttySysOption size");
    assert_eq!(align_of::<GhosttySysOption>(), 4, "GhosttySysOption align");
    assert_eq!(
        size_of::<GhosttySysRandomSecureFn>(),
        8,
        "GhosttySysRandomSecureFn size"
    );
    assert_eq!(
        align_of::<GhosttySysRandomSecureFn>(),
        8,
        "GhosttySysRandomSecureFn align"
    );
    assert_eq!(size_of::<GhosttyTerminal>(), 8, "GhosttyTerminal size");
    assert_eq!(align_of::<GhosttyTerminal>(), 8, "GhosttyTerminal align");
    assert_eq!(
        size_of::<GhosttyTerminalBellFn>(),
        8,
        "GhosttyTerminalBellFn size"
    );
    assert_eq!(
        align_of::<GhosttyTerminalBellFn>(),
        8,
        "GhosttyTerminalBellFn align"
    );
    assert_eq!(
        size_of::<GhosttyTerminalBoundary>(),
        4,
        "GhosttyTerminalBoundary size"
    );
    assert_eq!(
        align_of::<GhosttyTerminalBoundary>(),
        4,
        "GhosttyTerminalBoundary align"
    );
    assert_eq!(
        size_of::<GhosttyTerminalClipboardReadFn>(),
        8,
        "GhosttyTerminalClipboardReadFn size"
    );
    assert_eq!(
        align_of::<GhosttyTerminalClipboardReadFn>(),
        8,
        "GhosttyTerminalClipboardReadFn align"
    );
    assert_eq!(
        size_of::<GhosttyTerminalClipboardWriteFn>(),
        8,
        "GhosttyTerminalClipboardWriteFn size"
    );
    assert_eq!(
        align_of::<GhosttyTerminalClipboardWriteFn>(),
        8,
        "GhosttyTerminalClipboardWriteFn align"
    );
    assert_eq!(
        size_of::<GhosttyTerminalColorSchemeFn>(),
        8,
        "GhosttyTerminalColorSchemeFn size"
    );
    assert_eq!(
        align_of::<GhosttyTerminalColorSchemeFn>(),
        8,
        "GhosttyTerminalColorSchemeFn align"
    );
    assert_eq!(
        size_of::<GhosttyTerminalCompressionMode>(),
        4,
        "GhosttyTerminalCompressionMode size"
    );
    assert_eq!(
        align_of::<GhosttyTerminalCompressionMode>(),
        4,
        "GhosttyTerminalCompressionMode align"
    );
    assert_eq!(
        size_of::<GhosttyTerminalCompressionResult>(),
        4,
        "GhosttyTerminalCompressionResult size"
    );
    assert_eq!(
        align_of::<GhosttyTerminalCompressionResult>(),
        4,
        "GhosttyTerminalCompressionResult align"
    );
    assert_eq!(
        size_of::<GhosttyTerminalData>(),
        4,
        "GhosttyTerminalData size"
    );
    assert_eq!(
        align_of::<GhosttyTerminalData>(),
        4,
        "GhosttyTerminalData align"
    );
    assert_eq!(
        size_of::<GhosttyTerminalDesktopNotificationFn>(),
        8,
        "GhosttyTerminalDesktopNotificationFn size"
    );
    assert_eq!(
        align_of::<GhosttyTerminalDesktopNotificationFn>(),
        8,
        "GhosttyTerminalDesktopNotificationFn align"
    );
    assert_eq!(
        size_of::<GhosttyTerminalDeviceAttributesFn>(),
        8,
        "GhosttyTerminalDeviceAttributesFn size"
    );
    assert_eq!(
        align_of::<GhosttyTerminalDeviceAttributesFn>(),
        8,
        "GhosttyTerminalDeviceAttributesFn align"
    );
    assert_eq!(
        size_of::<GhosttyTerminalEnquiryFn>(),
        8,
        "GhosttyTerminalEnquiryFn size"
    );
    assert_eq!(
        align_of::<GhosttyTerminalEnquiryFn>(),
        8,
        "GhosttyTerminalEnquiryFn align"
    );
    assert_eq!(
        size_of::<GhosttyTerminalOption>(),
        4,
        "GhosttyTerminalOption size"
    );
    assert_eq!(
        align_of::<GhosttyTerminalOption>(),
        4,
        "GhosttyTerminalOption align"
    );
    assert_eq!(
        size_of::<GhosttyTerminalProgramStatusFn>(),
        8,
        "GhosttyTerminalProgramStatusFn size"
    );
    assert_eq!(
        align_of::<GhosttyTerminalProgramStatusFn>(),
        8,
        "GhosttyTerminalProgramStatusFn align"
    );
    assert_eq!(
        size_of::<GhosttyTerminalProgressReportFn>(),
        8,
        "GhosttyTerminalProgressReportFn size"
    );
    assert_eq!(
        align_of::<GhosttyTerminalProgressReportFn>(),
        8,
        "GhosttyTerminalProgressReportFn align"
    );
    assert_eq!(
        size_of::<GhosttyTerminalProgressState>(),
        4,
        "GhosttyTerminalProgressState size"
    );
    assert_eq!(
        align_of::<GhosttyTerminalProgressState>(),
        4,
        "GhosttyTerminalProgressState align"
    );
    assert_eq!(
        size_of::<GhosttyTerminalPwdChangedFn>(),
        8,
        "GhosttyTerminalPwdChangedFn size"
    );
    assert_eq!(
        align_of::<GhosttyTerminalPwdChangedFn>(),
        8,
        "GhosttyTerminalPwdChangedFn align"
    );
    assert_eq!(
        size_of::<GhosttyTerminalRenderHoldFn>(),
        8,
        "GhosttyTerminalRenderHoldFn size"
    );
    assert_eq!(
        align_of::<GhosttyTerminalRenderHoldFn>(),
        8,
        "GhosttyTerminalRenderHoldFn align"
    );
    assert_eq!(
        size_of::<GhosttyTerminalResetFn>(),
        8,
        "GhosttyTerminalResetFn size"
    );
    assert_eq!(
        align_of::<GhosttyTerminalResetFn>(),
        8,
        "GhosttyTerminalResetFn align"
    );
    assert_eq!(
        size_of::<GhosttyTerminalResizeWindowFn>(),
        8,
        "GhosttyTerminalResizeWindowFn size"
    );
    assert_eq!(
        align_of::<GhosttyTerminalResizeWindowFn>(),
        8,
        "GhosttyTerminalResizeWindowFn align"
    );
    assert_eq!(
        size_of::<GhosttyTerminalResizeWindowTag>(),
        4,
        "GhosttyTerminalResizeWindowTag size"
    );
    assert_eq!(
        align_of::<GhosttyTerminalResizeWindowTag>(),
        4,
        "GhosttyTerminalResizeWindowTag align"
    );
    assert_eq!(
        size_of::<GhosttyTerminalScreen>(),
        4,
        "GhosttyTerminalScreen size"
    );
    assert_eq!(
        align_of::<GhosttyTerminalScreen>(),
        4,
        "GhosttyTerminalScreen align"
    );
    assert_eq!(
        size_of::<GhosttyTerminalScrollViewportTag>(),
        4,
        "GhosttyTerminalScrollViewportTag size"
    );
    assert_eq!(
        align_of::<GhosttyTerminalScrollViewportTag>(),
        4,
        "GhosttyTerminalScrollViewportTag align"
    );
    assert_eq!(
        size_of::<GhosttyTerminalSemanticPromptFn>(),
        8,
        "GhosttyTerminalSemanticPromptFn size"
    );
    assert_eq!(
        align_of::<GhosttyTerminalSemanticPromptFn>(),
        8,
        "GhosttyTerminalSemanticPromptFn align"
    );
    assert_eq!(
        size_of::<GhosttyTerminalSizeFn>(),
        8,
        "GhosttyTerminalSizeFn size"
    );
    assert_eq!(
        align_of::<GhosttyTerminalSizeFn>(),
        8,
        "GhosttyTerminalSizeFn align"
    );
    assert_eq!(
        size_of::<GhosttyTerminalStringEnd>(),
        4,
        "GhosttyTerminalStringEnd size"
    );
    assert_eq!(
        align_of::<GhosttyTerminalStringEnd>(),
        4,
        "GhosttyTerminalStringEnd align"
    );
    assert_eq!(
        size_of::<GhosttyTerminalStringIntroducer>(),
        4,
        "GhosttyTerminalStringIntroducer size"
    );
    assert_eq!(
        align_of::<GhosttyTerminalStringIntroducer>(),
        4,
        "GhosttyTerminalStringIntroducer align"
    );
    assert_eq!(
        size_of::<GhosttyTerminalStringKind>(),
        4,
        "GhosttyTerminalStringKind size"
    );
    assert_eq!(
        align_of::<GhosttyTerminalStringKind>(),
        4,
        "GhosttyTerminalStringKind align"
    );
    assert_eq!(
        size_of::<GhosttyTerminalTitleChangedFn>(),
        8,
        "GhosttyTerminalTitleChangedFn size"
    );
    assert_eq!(
        align_of::<GhosttyTerminalTitleChangedFn>(),
        8,
        "GhosttyTerminalTitleChangedFn align"
    );
    assert_eq!(
        size_of::<GhosttyTerminalUnknownSequenceFn>(),
        8,
        "GhosttyTerminalUnknownSequenceFn size"
    );
    assert_eq!(
        align_of::<GhosttyTerminalUnknownSequenceFn>(),
        8,
        "GhosttyTerminalUnknownSequenceFn align"
    );
    assert_eq!(
        size_of::<GhosttyTerminalUnknownSequenceTag>(),
        4,
        "GhosttyTerminalUnknownSequenceTag size"
    );
    assert_eq!(
        align_of::<GhosttyTerminalUnknownSequenceTag>(),
        4,
        "GhosttyTerminalUnknownSequenceTag align"
    );
    assert_eq!(
        size_of::<GhosttyTerminalWritePtyFn>(),
        8,
        "GhosttyTerminalWritePtyFn size"
    );
    assert_eq!(
        align_of::<GhosttyTerminalWritePtyFn>(),
        8,
        "GhosttyTerminalWritePtyFn align"
    );
    assert_eq!(
        size_of::<GhosttyTerminalXtversionFn>(),
        8,
        "GhosttyTerminalXtversionFn size"
    );
    assert_eq!(
        align_of::<GhosttyTerminalXtversionFn>(),
        8,
        "GhosttyTerminalXtversionFn align"
    );
    assert_eq!(
        size_of::<GhosttyTrackedGridRef>(),
        8,
        "GhosttyTrackedGridRef size"
    );
    assert_eq!(
        align_of::<GhosttyTrackedGridRef>(),
        8,
        "GhosttyTrackedGridRef align"
    );
    assert_eq!(size_of::<GhosttyWriterFn>(), 8, "GhosttyWriterFn size");
    assert_eq!(align_of::<GhosttyWriterFn>(), 8, "GhosttyWriterFn align");
}

#[test]
fn verify_result_and_key_enum_values() {
    assert_eq!(GHOSTTY_SUCCESS.0, 0);
    assert_eq!(GHOSTTY_OUT_OF_MEMORY.0, -1);
    assert_eq!(GHOSTTY_INVALID_VALUE.0, -2);
    assert_eq!(GHOSTTY_OUT_OF_SPACE.0, -3);
    assert_eq!(GHOSTTY_NO_VALUE.0, -4);
    assert_eq!(GHOSTTY_IO_ERROR.0, -5);
    assert_eq!(GHOSTTY_LIMIT_EXCEEDED.0, -6);
    assert_eq!(GHOSTTY_REJECTED.0, -7);
    assert_eq!(GHOSTTY_UNSUPPORTED.0, -8);
    assert_eq!(GHOSTTY_RESULT_MAX_VALUE.0, i32::MAX);
}
