defmodule MyApp.BlaWorker do
  alias BlaLib.Client

  # bla worker
  def run_bla(bla_count) do
    bla_count + 1
  end
end
