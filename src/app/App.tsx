import { Navigate, Route, Routes } from "react-router-dom";
import { TitleBar } from "@/components/TitleBar";
import { RecorderPage } from "@/features/recorder/RecorderPage";
import { LibraryPage } from "@/features/library/LibraryPage";
import { PreviewPage } from "@/features/preview/PreviewPage";

export default function App() {
  return (
    <div className="relative h-full w-full overflow-hidden">
      <div className="app-backdrop" aria-hidden="true" />
      <div className="grain" aria-hidden="true" />
      <TitleBar />
      <main className="relative h-full pt-11">
        <Routes>
          <Route path="/" element={<RecorderPage />} />
          <Route path="/library" element={<LibraryPage />} />
          <Route path="/recordings/:id" element={<PreviewPage />} />
          <Route path="*" element={<Navigate to="/" replace />} />
        </Routes>
      </main>
    </div>
  );
}
