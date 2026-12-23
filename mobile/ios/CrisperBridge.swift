import Foundation
import UserNotifications
import AVFoundation
import Vision

/// Native iOS bridge companion for Crisper (Dioxus Native / zero-WebView).
///
/// Responsibilities wired via C-ABI / `objc2` from `src/platform/mod.rs`:
/// 1. Request permission and schedule local expiration reminders via `UNUserNotificationCenter`.
/// 2. Optionally accelerate barcode scanning & produce recognition using `Vision` (`VNDetectBarcodesRequest`
///    and CoreML image classification), feeding results into the same Rust `CachedProduct` /
///    `VisionCandidate` domain types.
public final class CrisperBridge {
    public static let shared = CrisperBridge()
    private init() {}

    public func requestNotificationPermission(completion: @escaping (Bool) -> Void) {
        UNUserNotificationCenter.current()
            .requestAuthorization(options: [.alert, .sound, .badge]) { granted, _ in
                completion(granted)
            }
    }

    public func scheduleNotification(
        id: String,
        title: String,
        body: String,
        year: Int,
        month: Int,
        day: Int,
        hour: Int
    ) {
        let content = UNMutableNotificationContent()
        content.title = title
        content.body = body
        content.sound = .default

        var comps = DateComponents()
        comps.year = year
        comps.month = month
        comps.day = day
        comps.hour = hour
        comps.minute = 0

        let trigger = UNCalendarNotificationTrigger(dateMatching: comps, repeats: false)
        let request = UNNotificationRequest(identifier: id, content: content, trigger: trigger)
        UNUserNotificationCenter.current().add(request)
    }

    public func detectBarcodes(in cgImage: CGImage, completion: @escaping ([String]) -> Void) {
        let request = VNDetectBarcodesRequest { req, _ in
            let codes = (req.results as? [VNBarcodeObservation])?
                .compactMap { $0.payloadStringValue } ?? []
            completion(codes)
        }
        request.symbologies = [.ean13, .ean8, .upce]
        let handler = VNImageRequestHandler(cgImage: cgImage, options: [:])
        try? handler.perform([request])
    }
}
