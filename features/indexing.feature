@indexing
Feature: Index a large project root
  As a developer with hundreds of projects under one folder
  I want to see and search my projects soon after adding the folder
  So that I can find and clean up projects without waiting for a full analysis

  Background:
    Given a root with many Git and folder projects

  Scenario: Projects appear while the first scan runs
    When I add the root
    Then projects are listed and searchable before the scan finishes
    And the footer shows how many projects have been found so far

  Scenario: Sizes and activity fill in by themselves
    Given the root has been scanned
    When I browse the projects
    Then build output sizes and activity appear without pressing a button
    And progress shows how many projects are still being checked

  Scenario: One ring shows how far indexing has come
    Given the root has been scanned
    When background checks and sizes are still running
    Then the side pane shows a whole-number percentage inside a ring that fills clockwise from the top
    And it names the stage that is running

  Scenario: Problems found while indexing are listed
    Given one project cannot be checked
    When indexing finishes
    Then the side pane says how many problems there are
    And each problem names the project and the reason

  Scenario: An unfinished pass is not a problem
    Given the app was closed during a scan
    When I start the app again
    Then the pass is finished without a warning

  Scenario: Clean one project while indexing runs
    Given a scan of the root is running
    When I clean one listed project from its details
    Then the cleanup review opens and can be confirmed
    But selecting several projects waits until the scan ends

  Scenario: Starting the app updates only what changed
    Given every project has been checked and sized
    And the app was closed while I edited one project
    When I start the app
    Then only the edited project is checked and sized again
    And no location is scanned again

  Scenario Outline: Starting the app finds projects added or removed meanwhile
    Given the app was closed
    And <change> under the root
    When I start the app
    Then the root is scanned again and the list shows the change

    Examples:
      | change                              |
      | a new project was created           |
      | a project was deleted outside the app |

  Scenario: Progress never moves back
    Given indexing is under way
    When more projects are found
    Then the percentage stays where it was or rises

  Scenario: One unreadable folder does not make every project stale
    Given one folder under the root cannot be read
    When the scan finishes
    Then every project the scan reached is current
    And older projects appear in the older-projects view

  Scenario: Saved results are reused until a project changes
    Given every project has been checked and sized
    When I refresh the root without changing any project
    Then the checks and sizes come back without measuring again

  Scenario: Building one project rechecks only that project
    Given every project has been checked and sized
    When a build writes new output in one project
    Then only that project is checked and sized again
    And the root is not scanned again

  Scenario: Reindex one project
    Given a project's size looks out of date
    When I reindex that project
    Then its size and activity are measured again
    And the other projects keep their saved results

  Scenario: Reindex a whole root
    When I reindex the root
    Then every project is found again and every README is reread
    And every size and activity check is measured again

  Scenario: Archive files are only files
    Given an ignored folder holds an archive file
    When I review a Deep clean of that project
    Then the archive file is listed by name and size like any other ignored file
    And its contents are never opened

  Scenario: See how indexing went
    When I open Indexing details for the root
    Then I see how many projects were found, how long the pass took and how soon the first project appeared
    And I see how many checks were reused or measured again and why

  Scenario: Package caches are not projects
    Given a game project keeps downloaded packages in a package cache
    When I scan its location
    Then the game is listed
    But none of the cached packages is listed

  Scenario: Entries from older rules leave at the next start
    Given a location was indexed before package caches were recognized
    When I start the app
    Then the location is scanned again once
    And the cached packages leave the list

  Scenario: A slow project near the end still finishes
    Given one large project is being measured
    When the project list refreshes
    Then its measurement continues
    And the side pane names the project being measured

  Scenario: A broken checkout is left out without a warning
    Given a folder points to a Git repository that no longer exists
    When I scan its location
    Then the scan completes without a problem
    And the folder is counted as left out in the indexing details

  Scenario: Moving a folder out of a location needs no rescan
    Given the app is running
    When I move a folder with no projects out of a location
    Then the location is not scanned again
    And projects that were inside a removed folder leave the list

  Scenario: Tool folders inside a project are part of it
    Given a folder project keeps tool folders such as agent or environment settings
    When I scan its location
    Then only the project itself is listed

  Scenario: Submodules stay with their repository
    Given a repository has submodules
    When I look at the project list
    Then the submodules are not listed
    But I can choose to show them

  Scenario: Agent skills are not projects
    Given a folder holds an agent skill
    When I scan its location
    Then the skill is not listed as a project

  Scenario: Only repositories are projects inside a folder project
    Given a folder project contains folders with their own README files and a Git repository
    When I scan its location
    Then the folder project and the repository are listed
    But the other folders are not

  @pa_8_6
  Scenario: See the current compiler output size after restarting
    Given I built a larger assembly while the catalog was closed
    When I reopen the catalog
    Then its output estimate matches the new Clean review

  @pa_8_9
  Scenario: Estimates refresh without moving projects
    Given a project has a previous build size estimate
    When I ask Projectarium to check the project again
    Then the previous estimate remains visible until the new estimate arrives
    And the project keeps its place in the unsorted list
