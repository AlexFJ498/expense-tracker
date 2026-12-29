import { createRoot } from "react-dom/client";
import MonthlyReview from "./MonthlyReview";
import "./summary.css";

if (import.meta.env.DEV) {
  createRoot(document.getElementById("preview")!).render(<MonthlyReview />);
}
